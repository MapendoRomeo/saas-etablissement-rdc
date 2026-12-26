"use client";

/**
 * Remises et exonérations (US-13-06) : une personne demande, une autre décide.
 * Une remise approuvée se déduit des factures créées ensuite.
 */

import * as React from "react";
import { Clock3, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixOptionnel,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { APLATS } from "@/components/patterns/aplats";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
} from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  enUniteMineure,
  formatDate,
  formatMontant,
  parseLocalizedNumber,
  type Currency,
} from "@/lib/format";
import { useAnnee, usePermissions, useSession } from "@/lib/session";
import { StatutDocument, TitreDocument } from "@/features/documents/actions";
import {
  DocumentsLies,
  useDocumentsLies,
} from "@/features/documents/documents-lies";
import { NATURES_REMISE, valeurRemise } from "@/features/finance/affichage";
import type {
  Auteur,
  EleveRef,
  Frais,
  NatureRemise,
  Remise,
} from "@/features/finance/types";
import { cn } from "@/lib/utils";

const CHEMIN = "/finance/discounts";
const STATUTS: Record<Remise["status"], string> = {
  pending: "À décider",
  approved: "Approuvée",
  rejected: "Refusée",
};
const NATURES = Object.entries(NATURES_REMISE).map(([valeur, libelle]) => ({
  valeur,
  libelle,
}));
const natureDe = (remise: Remise) =>
  NATURES_REMISE[remise.nature ?? "reduction"];

const schema = z
  .object({
    student_id: choixRequis("Choisissez l'élève concerné."),
    fee_id: choixOptionnel(),
    nature: z.enum(["reduction", "exemption", "scholarship"]),
    discount_type: z.enum(["percentage", "fixed"]),
    percentage: z.string(),
    amount_minor: z.string(),
    currency: z.enum(["USD", "CDF"]),
    reason: z
      .string()
      .trim()
      .min(5, "Expliquez la remise en quelques mots.")
      .max(500, "500 caractères au maximum."),
  })
  .superRefine((valeurs, contexte) => {
    if (valeurs.discount_type === "percentage") {
      const taux = parseLocalizedNumber(valeurs.percentage);
      if (taux === null || taux <= 0 || taux > 100) {
        contexte.addIssue({
          code: "custom",
          path: ["percentage"],
          message: "Indiquez un pourcentage entre 0,01 et 100.",
        });
      }
    } else if (!enUniteMineure(valeurs.amount_minor, valeurs.currency)) {
      contexte.addIssue({
        code: "custom",
        path: ["amount_minor"],
        message: "Indiquez un montant valide dans cette devise.",
      });
    }
  });

type Saisie = z.output<typeof schema>;

function FormulaireRemise({
  anneeId,
  surFin,
  surCreation,
}: {
  anneeId: string;
  surFin: () => void;
  surCreation: (remise: Remise) => void;
}) {
  const frais = useLecture<{ items: Frais[] }>("/finance/fees", {
    parametres: { year_id: anneeId, active: true },
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      student_id: "",
      fee_id: "",
      nature: "reduction" satisfies NatureRemise,
      discount_type: "percentage",
      percentage: "",
      amount_minor: "",
      currency: "USD",
      reason: "",
    },
  });
  const demander = useEcriture<Saisie, Remise>({
    chemin: CHEMIN,
    corps: (saisie) => ({
      year_id: anneeId,
      student_id: saisie.student_id,
      fee_id: saisie.fee_id,
      nature: saisie.nature,
      discount_type: saisie.discount_type,
      reason: saisie.reason,
      ...(saisie.discount_type === "percentage"
        ? { percentage: saisie.percentage.replace(/\s/g, "").replace(",", ".") }
        : {
            amount_minor: enUniteMineure(saisie.amount_minor, saisie.currency),
            currency: saisie.currency,
          }),
    }),
    invalide: [CHEMIN, "/finance/balances"],
    succes: "Demande envoyée. Une autre personne doit la décider.",
    apresSucces: surCreation,
  });
  const [type, fraisId] = formulaire.watch(["discount_type", "fee_id"]);
  // Un montant fixe suit la devise du frais visé.
  const visee = frais.data?.items.find((f) => f.id === fraisId)?.currency;
  React.useEffect(() => {
    if (visee) formulaire.setValue("currency", visee);
  }, [visee, formulaire]);

  return (
    <Formulaire formulaire={formulaire} surEnvoi={demander.mutateAsync}>
      <ChampSegmente nom="nature" libelle="Nature" segments={NATURES} />
      <ChampRecherche<EleveRef>
        nom="student_id"
        libelle="Élève"
        chemin="/students"
        cleDe={(eleve) => eleve.id}
        libelleDe={(eleve) => eleve.display_name}
        detailDe={(eleve) => eleve.matricule}
      />
      <ChampChoix
        nom="fee_id"
        libelle="Frais concerné"
        facultatif
        invite="Tous les frais de l'année"
        optionVide="Tous les frais de l'année"
        options={(frais.data?.items ?? []).map((f) => ({
          valeur: f.id,
          libelle: `${f.name} (${formatMontant(f.amount_minor, f.currency)})`,
        }))}
      />
      <ChampSegmente
        nom="discount_type"
        libelle="Forme de la remise"
        segments={[
          { valeur: "percentage", libelle: "Pourcentage" },
          { valeur: "fixed", libelle: "Montant fixe" },
        ]}
      />
      {type === "percentage" ? (
        <ChampTexte
          nom="percentage"
          libelle="Pourcentage"
          inputMode="decimal"
          aide="100 pour une exonération totale."
        />
      ) : (
        <RangeeChamps>
          <ChampTexte
            nom="amount_minor"
            libelle="Montant pour l'année"
            inputMode="decimal"
          />
          <ChampChoix
            nom="currency"
            libelle="Devise"
            desactive={visee !== undefined}
            options={(["USD", "CDF"] satisfies Currency[]).map((devise) => ({
              valeur: devise,
              libelle: devise,
            }))}
          />
        </RangeeChamps>
      )}
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        maxLength={500}
        aide="La famille de l'élève pourra le lire."
      />
      <ActionsFormulaire
        libelle="Demander la remise"
        libelleEnCours="Envoi…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function detailApplication(remise: Remise): string | null {
  if (remise.status !== "approved") return null;
  const deduit = remise.applied
    .map((a) => formatMontant(a.amount_minor, a.currency))
    .join(" et ");
  if (remise.discount_type === "percentage") {
    return deduit ? `${deduit} déduits` : "Pas encore déduite";
  }
  return `Reste ${formatMontant(remise.remaining_minor ?? 0, remise.currency ?? "USD")}`;
}

/** Une remise, qui l'a demandée, qui l'a décidée et la pièce qui la justifie. */
function FicheRemise({ remise: r }: { remise: Remise }) {
  const { lectureSeule } = useAnnee();
  const signature = (auteur: Auteur, date: string) =>
    `${auteur?.label ?? "—"}, le ${formatDate(date)}`;
  const application = detailApplication(r);
  return (
    <div className="flex flex-col gap-6">
      <div
        className={cn(
          "@container flex flex-col gap-2 rounded-xl p-6",
          r.status === "rejected" ? APLATS.brume : APLATS.beurre,
        )}
      >
        <span className="text-small font-semibold">
          {r.fee?.name ?? "Tous les frais de l'année"}
        </span>
        <GrandChiffre>{valeurRemise(r)}</GrandChiffre>
        {application ? <span className="text-small">{application}</span> : null}
      </div>
      <ListeDefinitions
        elements={[
          { libelle: "Nature", valeur: natureDe(r) },
          { libelle: "État", valeur: STATUTS[r.status] },
          { libelle: "Motif", valeur: r.reason },
          ...(r.requested_by
            ? [
                {
                  libelle: "Demandée par",
                  valeur: signature(r.requested_by, r.created_at),
                },
              ]
            : []),
          ...(r.decided_by && r.decided_at
            ? [
                {
                  libelle:
                    r.status === "approved" ? "Approuvée par" : "Refusée par",
                  valeur: signature(r.decided_by, r.decided_at),
                },
              ]
            : []),
          ...(r.decision_note
            ? [{ libelle: "Mot à la famille", valeur: r.decision_note }]
            : []),
        ]}
      />
      {/* Pièce interne : l'API n'en donne aucune à une famille, pas plus que le
          nom du demandeur. */}
      {r.requested_by ? (
        <DocumentsLies
          type="discount"
          id={r.id}
          libelle={r.student.display_name}
          titre="Justificatif"
          lectureSeule={lectureSeule}
        />
      ) : null}
    </div>
  );
}

/** Ce que le demandeur a joint, à lire avant de trancher. */
function JustificatifADecider({ remise }: { remise: Remise }) {
  const { lisible, lecture } = useDocumentsLies("discount", remise.id);
  if (!lisible) return null;
  const recherche = <p role="status">Recherche d&apos;un justificatif…</p>;
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Le justificatif n'a pas pu être chargé."
      chargement={recherche}
    >
      {({ items }) =>
        // La pièce suit la demande : une absence lue à une ouverture précédente
        // ne s'affirme pas avant la relecture.
        items.length === 0 && lecture.isFetching ? (
          recherche
        ) : items.length === 0 ? (
          <p>Aucun justificatif n&apos;est joint.</p>
        ) : (
          <ul
            aria-label="Justificatif"
            className="flex flex-col gap-3 rounded-lg bg-structure px-4 py-3 text-texte-1"
          >
            {items.map((piece) => (
              <li
                key={piece.id}
                className="flex items-center justify-between gap-4"
              >
                <span className="wrap-anywhere">
                  <TitreDocument document={piece} />
                </span>
                <span className="shrink-0">
                  <StatutDocument document={piece} />
                </span>
              </li>
            ))}
          </ul>
        )
      }
    </EtatLecture>
  );
}

type Decision = { remise: Remise; accord: boolean; mot: string };

/** `joindre` : la demande vient de partir, sa pièce peut suivre aussitôt. */
type Panneau =
  | { type: "demander" }
  | { type: "voir" | "joindre"; remise: Remise };

export function EcranRemises() {
  const { annee, lectureSeule } = useAnnee();
  const { peut, peutTout, souscrit } = usePermissions();
  const moi = useSession().user.id;
  const gerer = peut("fee.manage") && !lectureSeule && annee !== null;
  const joindre =
    peutTout(["document.read", "document.upload"]) && souscrit("documents");
  const [panneau, setPanneau] = React.useState<Panneau | null>(null);
  const [decision, setDecision] = React.useState<Decision | null>(null);
  const idMot = React.useId();
  const liste = useListe<Remise>(annee ? CHEMIN : null, {
    filtres: ["status", "nature"],
    parametres: { year_id: annee?.id },
  });
  const decider = useEcriture<Decision, Remise>({
    chemin: ({ remise, accord }) =>
      `${CHEMIN}/${remise.id}/${accord ? "approve" : "reject"}`,
    corps: ({ mot }) => ({ note: mot.trim() || null }),
    invalide: [CHEMIN, "/finance/balances"],
    succes: (remise) =>
      remise.status === "approved" ? "Remise approuvée." : "Remise refusée.",
    apresSucces: () => setDecision(null),
  });
  const ouvrir = (remise: Remise, accord: boolean) => {
    decider.reset();
    setDecision({ remise, accord, mot: "" });
  };
  const ajouter = (variante: "primary" | "secondary") =>
    gerer ? (
      <Button
        variant={variante}
        onClick={() => setPanneau({ type: "demander" })}
      >
        <Plus aria-hidden="true" className="size-4.5" />
        Demander une remise
      </Button>
    ) : null;

  return (
    <CorpsPage>
      <EntetePage titre="Remises" precision={annee?.name} actions={ajouter("primary")} />
      <TableauListe
        liste={liste}
        legende="Remises et exonérations"
        entite={{ singulier: "remise", pluriel: "remises" }}
        recherche="Rechercher un élève"
        filtres={[
          {
            cle: "status",
            libelle: "État",
            options: Object.entries(STATUTS).map(([valeur, libelle]) => ({
              valeur,
              libelle,
            })),
          },
          { cle: "nature", libelle: "Nature", options: NATURES },
        ]}
        cle={(remise) => remise.id}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            triable: true,
            rendu: (remise) => (
              <span className="flex items-center gap-3">
                <Initiales
                  nom={remise.student.display_name}
                  className="max-md:hidden"
                />
                <span className="flex min-w-0 flex-col items-start">
                  <button
                    type="button"
                    onClick={() => setPanneau({ type: "voir", remise })}
                    className="text-left font-semibold hover:underline"
                  >
                    {remise.student.display_name}
                  </button>
                  <span className="text-caption font-normal text-texte-2">
                    {remise.class?.display_name ?? remise.student.matricule}
                  </span>
                </span>
              </span>
            ),
          },
          {
            cle: "value",
            titre: "Remise",
            alignement: "droite",
            mobile: "valeur",
            rendu: (remise) => (
              <span className="flex flex-col items-end">
                <span className="text-headline font-semibold">
                  {valeurRemise(remise)}
                </span>
                <span className="text-caption text-texte-2">
                  {detailApplication(remise)}
                </span>
              </span>
            ),
          },
          {
            cle: "nature",
            titre: "Nature",
            mobile: "precision",
            rendu: natureDe,
          },
          {
            cle: "fee",
            titre: "Frais concerné",
            rendu: (remise) => remise.fee?.name ?? "Tous les frais",
          },
          {
            cle: "reason",
            titre: "Motif",
            secondaire: true,
            mobile: "precision",
            className: "max-w-70 whitespace-normal",
            rendu: (remise) => remise.reason,
          },
          {
            cle: "created_at",
            titre: "Demandée par",
            triable: true,
            secondaire: true,
            mobile: "masquee",
            rendu: (remise) =>
              `${remise.requested_by?.label ?? "—"}, le ${formatDate(remise.created_at)}`,
          },
          {
            cle: "status",
            titre: "État",
            rendu: (remise) =>
              remise.status === "pending" ? (
                <span className="flex flex-col">
                  <Statut ton="warning" icone={Clock3}>
                    À décider
                  </Statut>
                  {gerer && remise.requested_by?.user_id === moi ? (
                    <span className="text-caption text-texte-2">
                      par une autre personne
                    </span>
                  ) : null}
                </span>
              ) : (
                <Statut>{STATUTS[remise.status]}</Statut>
              ),
          },
        ]}
        actions={
          gerer
            ? (remise) =>
                remise.status !== "pending" ||
                remise.requested_by?.user_id === moi ? null : (
                  <span className="inline-flex gap-1">
                    <Button
                      variant="secondary"
                      size="sm"
                      aria-label={`Approuver la remise de ${remise.student.display_name}`}
                      onClick={() => ouvrir(remise, true)}
                    >
                      Approuver
                    </Button>
                    <Button
                      variant="danger"
                      size="sm"
                      aria-label={`Refuser la remise de ${remise.student.display_name}`}
                      onClick={() => ouvrir(remise, false)}
                    >
                      Refuser
                    </Button>
                  </span>
                )
            : undefined
        }
        vide={
          <EmptyState
            title="Aucune remise pour cette année."
            description="Une remise approuvée se déduit des factures créées ensuite."
            action={ajouter("secondary")}
          />
        }
      />

      <Sheet
        open={panneau !== null}
        onOpenChange={(ouvert) => !ouvert && setPanneau(null)}
      >
        {panneau?.type === "demander" && annee ? (
          <SheetContent
            titre="Demander une remise"
            description="Une autre personne devra l'approuver. Les factures déjà émises ne changent pas."
          >
            <FormulaireRemise
              anneeId={annee.id}
              surFin={() => setPanneau(null)}
              surCreation={(remise) =>
                setPanneau(joindre ? { type: "joindre", remise } : null)
              }
            />
          </SheetContent>
        ) : panneau && panneau.type !== "demander" ? (
          <SheetContent
            titre={`Remise : ${panneau.remise.student.display_name}`}
            description={
              panneau.type === "joindre"
                ? "Demande envoyée. Joignez la pièce qui la justifie, si vous en avez une."
                : (panneau.remise.class?.display_name ??
                  panneau.remise.student.matricule)
            }
          >
            <FicheRemise remise={panneau.remise} />
          </SheetContent>
        ) : null}
      </Sheet>

      <ConfirmDialog
        open={decision !== null}
        onOpenChange={(ouvert) => !ouvert && setDecision(null)}
        title={
          decision?.accord ? "Approuver cette remise ?" : "Refuser cette remise ?"
        }
        description={
          decision ? (
            <>
              <p className="text-texte-1">
                {natureDe(decision.remise)} : {valeurRemise(decision.remise)}{" "}
                pour{" "}
                {decision.remise.student.display_name},{" "}
                {decision.remise.fee
                  ? `sur « ${decision.remise.fee.name} »`
                  : "sur tous les frais de l'année"}
                .
              </p>
              <p>Motif : {decision.remise.reason}</p>
              <JustificatifADecider remise={decision.remise} />
              <FormField
                id={idMot}
                label="Mot pour la famille"
                help="Prévenue de la décision, elle lira ce mot dans l'application, sans votre nom."
                optional
                className="py-1"
              >
                <Textarea
                  value={decision.mot}
                  rows={2}
                  maxLength={500}
                  disabled={decider.isPending}
                  onChange={({ target }) =>
                    setDecision({ ...decision, mot: target.value })
                  }
                />
              </FormField>
              <p>
                {decision.accord
                  ? "Elle se déduira des prochaines factures de l'élève. Les factures déjà émises ne changent pas."
                  : "La demande sera close. Une nouvelle demande restera possible."}
              </p>
            </>
          ) : null
        }
        variant={decision?.accord ? "primary" : "destructive"}
        confirmLabel={
          decision?.accord ? "Approuver la remise" : "Refuser la remise"
        }
        loading={decider.isPending}
        loadingLabel="Enregistrement…"
        error={decider.error?.message}
        onConfirm={() => decision && decider.mutate(decision)}
      />
    </CorpsPage>
  );
}
