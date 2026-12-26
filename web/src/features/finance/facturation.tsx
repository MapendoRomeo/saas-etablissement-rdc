"use client";

/**
 * Facturation des frais (US-13-02) : une classe, un grade ou un élève. Rien
 * n'est écrit avant l'aperçu, et l'émission envoie les totaux de l'aperçu
 * accepté : s'ils ont changé entre-temps, l'API refuse et l'aperçu se relance.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { BarreActions } from "@/components/patterns/barre-actions";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import {
  decrireApplicabilite,
  pluriel,
} from "@/features/finance/affichage";
import { NOM_DEVISE } from "@/features/finance/montants";
import { useClasses, useStructure } from "@/features/finance/referentiels";
import type {
  ApercuLot,
  EleveApercu,
  EleveRef,
  Frais,
  ResultatLot,
  TotalLot,
} from "@/features/finance/types";

type Portee = "class_id" | "grade_id" | "student_id";
type Cible = { id: string; libelle: string; detail?: string };
type Demande = {
  year_id: string;
  fee_ids: string[];
} & Partial<Record<Portee, string>>;

const PORTEES: { valeur: Portee; libelle: string }[] = [
  { valeur: "class_id", libelle: "Une classe" },
  { valeur: "grade_id", libelle: "Un grade" },
  { valeur: "student_id", libelle: "Un élève" },
];

function ChoixCible({
  portee,
  anneeId,
  valeur,
  surChangement,
  erreur,
}: {
  portee: Portee;
  anneeId: string;
  valeur: Cible | null;
  surChangement: (cible: Cible | null) => void;
  erreur?: string;
}) {
  const { options: classes } = useClasses(anneeId);
  const { grades } = useStructure();
  const id = React.useId();
  const commun = {
    cleDe: (cible: Cible) => cible.id,
    libelleDe: (cible: Cible) => cible.libelle,
    detailDe: (cible: Cible) => cible.detail,
    valeur,
    surChangement,
  };
  const enCibles = (options: { valeur: string; libelle: string }[]) =>
    options.map(({ valeur: cle, libelle }) => ({ id: cle, libelle }));
  if (portee === "student_id") {
    return (
      <FormField id={id} label="Élève" error={erreur} required>
        {(controle) => (
          <SelecteurRecherche<EleveRef>
            {...controle}
            chemin="/students"
            cleDe={(eleve) => eleve.id}
            libelleDe={(eleve) => eleve.display_name}
            detailDe={(eleve) => eleve.matricule}
            invite="Nom ou matricule"
            valeur={
              valeur
                ? {
                    id: valeur.id,
                    display_name: valeur.libelle,
                    matricule: valeur.detail ?? "",
                  }
                : null
            }
            surChangement={(eleve) =>
              surChangement(
                eleve && {
                  id: eleve.id,
                  libelle: eleve.display_name,
                  detail: eleve.matricule,
                },
              )
            }
          />
        )}
      </FormField>
    );
  }
  const parClasse = portee === "class_id";
  return (
    <FormField
      id={id}
      label={parClasse ? "Classe" : "Grade"}
      error={erreur}
      required
    >
      {(controle) => (
        <SelecteurRecherche<Cible>
          {...controle}
          {...commun}
          options={enCibles(parClasse ? classes : grades)}
          invite={parClasse ? "Choisir une classe" : "Choisir un grade"}
        />
      )}
    </FormField>
  );
}

function ChoixFrais({
  frais,
  choisis,
  surChangement,
}: {
  frais: readonly Frais[];
  choisis: ReadonlySet<string>;
  surChangement: (choisis: Set<string>) => void;
}) {
  const prefixe = React.useId();
  return (
    <ul className="flex flex-col gap-1.5">
      {frais.map((f) => {
        const id = `${prefixe}-${f.id}`;
        return (
          <li
            key={f.id}
            // Toute la ligne se choisit : le libellé couvre la ligne entière.
            className="relative flex min-h-16 items-center gap-4 rounded-lg bg-structure px-5 py-3 transition-colors hover:bg-survol has-data-[state=checked]:bg-selection"
          >
            <Checkbox
              id={id}
              checked={choisis.has(f.id)}
              onCheckedChange={(coche) => {
                const suivants = new Set(choisis);
                if (coche === true) suivants.add(f.id);
                else suivants.delete(f.id);
                surChangement(suivants);
              }}
            />
            <label
              htmlFor={id}
              className="flex min-w-0 flex-1 cursor-pointer flex-col after:absolute after:inset-0 after:rounded-lg"
            >
              <span className="text-headline font-semibold">{f.name}</span>
              <span className="text-caption text-texte-2">
                {f.mandatory ? "Obligatoire" : "Facultatif"} ·{" "}
                {decrireApplicabilite(f.applicabilities)}
              </span>
            </label>
            <span className="shrink-0 text-headline font-semibold tabular">
              {formatMontant(f.amount_minor, f.currency)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

const montantsLot = (totaux: readonly TotalLot[]) =>
  totaux
    .map((total) => formatMontant(total.total_minor, total.currency))
    .join(" et ");

const nombreFactures = (totaux: readonly TotalLot[]) =>
  totaux.reduce((somme, total) => somme + total.invoice_count, 0);

function MontantsEleve({ eleve }: { eleve: EleveApercu }) {
  return (
    <span className="flex flex-col items-end">
      {eleve.invoices.map((facture) => (
        <React.Fragment key={facture.currency}>
          <span>{formatMontant(facture.total_minor, facture.currency)}</span>
          {facture.discount_minor > 0 ? (
            <span className="text-caption text-texte-2">
              remise de{" "}
              {formatMontant(facture.discount_minor, facture.currency)}
            </span>
          ) : null}
        </React.Fragment>
      ))}
      {eleve.invoices.length === 0 ? "—" : null}
    </span>
  );
}

const SITUATIONS: Record<EleveApercu["status"], string> = {
  to_invoice: "À facturer",
  up_to_date: "Déjà facturé",
  no_fee: "Aucun frais applicable",
};

function Apercu({ apercu }: { apercu: ApercuLot }) {
  const autres = [
    apercu.up_to_date_count > 0 &&
      `${pluriel(apercu.up_to_date_count, "élève")} déjà ${apercu.up_to_date_count > 1 ? "facturés" : "facturé"}`,
    apercu.no_fee_count > 0 &&
      `${pluriel(apercu.no_fee_count, "élève")} sans frais applicable`,
  ].filter(Boolean);
  return (
    <SectionPage
      titre={`Aperçu : ${apercu.scope_label}`}
      aide={
        apercu.to_invoice_count > 0
          ? [
              `${pluriel(nombreFactures(apercu.totals), "facture")} pour ${pluriel(apercu.to_invoice_count, "élève")}, total ${montantsLot(apercu.totals)}`,
              ...autres,
            ].join(" · ")
          : undefined
      }
    >
      {apercu.to_invoice_count === 0 ? (
        <Alerte titre="Rien à facturer">
          {apercu.student_count === 0
            ? "Aucun élève n'est inscrit ici pour cette année."
            : `${autres.join(" · ")}. Relancer la facturation ne crée jamais de doublon.`}
        </Alerte>
      ) : (
        <ChiffresCles
          chiffres={[
            {
              libelle: "À émettre",
              valeur: String(nombreFactures(apercu.totals)),
              contexte: `pour ${pluriel(apercu.to_invoice_count, "élève")} sur ${apercu.student_count}`,
              aplat: "lilas",
            },
            ...apercu.totals.map((total) => ({
              libelle: `Total en ${NOM_DEVISE[total.currency]}`,
              valeur: formatMontant(total.total_minor, total.currency),
              contexte: pluriel(total.invoice_count, "facture"),
              aplat: total.currency === "USD" ? ("menthe" as const) : ("ciel" as const),
            })),
          ]}
        />
      )}
      {apercu.student_count > 0 ? (
        <Tableau
          dense
          legende="Aperçu de la facturation par élève"
          lignes={apercu.students}
          cle={(eleve) => eleve.enrollment_id}
          colonnes={[
            {
              cle: "student",
              titre: "Élève",
              rendu: (eleve) => eleve.student.display_name,
            },
            {
              cle: "class",
              titre: "Classe",
              rendu: (eleve) => eleve.class.display_name,
            },
            {
              cle: "fees",
              titre: "Frais",
              secondaire: true,
              mobile: "masquee",
              className: "whitespace-normal",
              rendu: (eleve) =>
                eleve.invoices
                  .flatMap((facture) => facture.lines)
                  .map((ligne) => ligne.description)
                  .join(", ") || "—",
            },
            {
              cle: "due_date",
              titre: "Dernière échéance",
              mobile: "masquee",
              rendu: (eleve) =>
                eleve.invoices.length > 0
                  ? formatDate(
                      eleve.invoices.map((f) => f.due_date).sort().at(-1)!,
                    )
                  : "—",
            },
            {
              cle: "status",
              titre: "Situation",
              rendu: (eleve) => <Statut>{SITUATIONS[eleve.status]}</Statut>,
            },
            {
              cle: "total",
              titre: "Montant",
              alignement: "droite",
              mobile: "valeur",
              rendu: (eleve) => <MontantsEleve eleve={eleve} />,
            },
          ]}
        />
      ) : null}
    </SectionPage>
  );
}

function Parcours({
  anneeId,
  frais,
}: {
  anneeId: string;
  frais: readonly Frais[];
}) {
  const router = useRouter();
  const [portee, setPortee] = React.useState<Portee>("class_id");
  const [cible, setCible] = React.useState<Cible | null>(null);
  const [choisis, setChoisis] = React.useState<ReadonlySet<string>>(
    () => new Set(frais.filter((f) => f.mandatory).map((f) => f.id)),
  );
  const [controle, setControle] = React.useState(false);
  const [confirmation, setConfirmation] = React.useState(false);
  const zoneApercu = React.useRef<HTMLDivElement>(null);

  const apercevoir = useEcriture<Demande, ApercuLot>({
    chemin: "/finance/invoices/batch/preview",
    apresSucces: () =>
      requestAnimationFrame(() => zoneApercu.current?.focus()),
  });
  const facturer = useEcriture<
    Demande & { issue: boolean; expected_totals: TotalLot[] },
    ResultatLot
  >({
    chemin: "/finance/invoices/batch",
    idempotente: true,
    invalide: ["/finance"],
    succes: (lot) =>
      lot.issued
        ? `${pluriel(lot.created_count, "facture émise", "factures émises")} pour ${lot.scope_label}.`
        : `${pluriel(lot.created_count, "brouillon gardé", "brouillons gardés")} pour ${lot.scope_label}. Aucune famille n'est prévenue.`,
    apresSucces: (lot) => {
      setConfirmation(false);
      const [seule, autre] = lot.invoices;
      if (seule && !autre) {
        router.push(`/finances/factures/${seule.id}`);
        return;
      }
      const filtres = new URLSearchParams();
      if (!lot.issued) filtres.set("status", "draft");
      if (portee === "class_id" && cible) filtres.set("class_id", cible.id);
      const suite = filtres.toString();
      router.push(`/finances/factures${suite ? `?${suite}` : ""}`);
    },
  });

  const demande: Demande | null = cible
    ? { year_id: anneeId, [portee]: cible.id, fee_ids: [...choisis] }
    : null;
  /** Tout changement de choix périme l'aperçu affiché. */
  function changer(action: () => void) {
    action();
    apercevoir.reset();
    facturer.reset();
  }
  function lancerApercu() {
    setControle(true);
    facturer.reset();
    if (demande && choisis.size > 0) apercevoir.mutate(demande);
  }
  const apercu = apercevoir.data;
  const perime = facturer.error?.code === "PREVIEW_STALE";
  const aEmettre = apercu ? nombreFactures(apercu.totals) : 0;
  function creer(issue: boolean) {
    if (!demande || !apercu) return;
    facturer.mutate({ ...demande, issue, expected_totals: apercu.totals });
  }

  return (
    <>
      <SectionPage titre="Qui facturer">
        <ChoixSegmente
          libelle="Portée de la facturation"
          segments={PORTEES}
          valeur={portee}
          surChangement={(valeur) =>
            changer(() => {
              setPortee(valeur as Portee);
              setCible(null);
              setControle(false);
            })
          }
          className="self-start"
        />
        <div className="max-w-formulaire">
          <ChoixCible
            key={portee}
            portee={portee}
            anneeId={anneeId}
            valeur={cible}
            surChangement={(valeur) => changer(() => setCible(valeur))}
            erreur={
              controle && !cible
                ? "Choisissez qui facturer avant de voir l'aperçu."
                : undefined
            }
          />
        </div>
      </SectionPage>

      <SectionPage
        titre="Frais à facturer"
        aide="Un frais déjà facturé à un élève cette année n'est jamais facturé deux fois."
      >
        <div className="max-w-fiche">
          <ChoixFrais
            frais={frais}
            choisis={choisis}
            surChangement={(valeurs) => changer(() => setChoisis(valeurs))}
          />
        </div>
        {controle && choisis.size === 0 ? (
          <p role="alert" className="text-caption text-danger">
            Choisissez au moins un frais.
          </p>
        ) : null}
      </SectionPage>

      {apercevoir.error ? (
        <AlerteErreur
          titre={apercevoir.error.message}
          details={apercevoir.error.details}
          requestId={apercevoir.error.requestId}
        />
      ) : null}
      {/* Un refus d'émettre se lit dans la confirmation ; ici, celui d'un brouillon. */}
      {facturer.error && !perime && !confirmation ? (
        <AlerteErreur
          titre={facturer.error.message}
          details={facturer.error.details}
          requestId={facturer.error.requestId}
        />
      ) : null}
      {perime ? (
        <Alerte
          ton="attention"
          titre={facturer.error?.message}
          action={
            <Button variant="secondary" onClick={lancerApercu}>
              Relancer l&apos;aperçu
            </Button>
          }
        />
      ) : null}
      <div
        ref={zoneApercu}
        tabIndex={-1}
        className="outline-none"
        aria-busy={apercevoir.isPending || undefined}
      >
        {apercevoir.isPending ? (
          <SkeletonTable rows={6} columns={5} />
        ) : apercu ? (
          <Apercu apercu={apercu} />
        ) : null}
      </div>

      <BarreActions
        resume={
          apercu
            ? `${pluriel(aEmettre, "facture")}${aEmettre > 0 ? ` · ${montantsLot(apercu.totals)}` : ""}`
            : pluriel(choisis.size, "frais choisi", "frais choisis")
        }
      >
        <Button
          variant={aEmettre > 0 ? "secondary" : "primary"}
          loading={apercevoir.isPending}
          loadingText="Calcul…"
          onClick={lancerApercu}
        >
          {apercu ? "Actualiser l'aperçu" : "Voir l'aperçu"}
        </Button>
        {aEmettre > 0 && !perime ? (
          <>
            <Button
              variant="secondary"
              loading={facturer.isPending && !confirmation}
              loadingText="Préparation…"
              onClick={() => creer(false)}
            >
              Garder en brouillon
            </Button>
            <Button
              onClick={() => {
                facturer.reset();
                setConfirmation(true);
              }}
            >
              {`Émettre ${pluriel(aEmettre, "facture")}`}
            </Button>
          </>
        ) : null}
      </BarreActions>

      <ConfirmDialog
        open={confirmation && !perime}
        onOpenChange={setConfirmation}
        title={`Émettre ${pluriel(aEmettre, "facture")} ?`}
        description={
          apercu ? (
            <>
              <p className="text-texte-1">
                {apercu.scope_label} · {montantsLot(apercu.totals)}
              </p>
              <p>
                Chaque facture recevra un numéro définitif et les familles
                seront prévenues. Une facture émise ne se modifie plus : une
                erreur se corrige par un avoir.
              </p>
            </>
          ) : null
        }
        confirmLabel={`Émettre ${pluriel(aEmettre, "facture")}`}
        loading={facturer.isPending}
        loadingLabel="Émission…"
        error={facturer.error?.message}
        onConfirm={() => creer(true)}
      />
    </>
  );
}

export function EcranFacturation() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const lecture = useLecture<{ items: Frais[] }>(
    annee ? "/finance/fees" : null,
    { parametres: { year_id: annee?.id, active: true } },
  );
  return (
    <CorpsPage>
      <EntetePage titre="Facturer des frais" precision={annee?.name} />
      {!annee ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="La facturation porte sur les élèves inscrits dans une année."
        />
      ) : !peut("invoice.create") || lectureSeule ? (
        <Alerte titre="Facturation indisponible">
          {lectureSeule
            ? "Cette année est clôturée : elle se consulte sans se modifier."
            : "Votre rôle ne permet pas de facturer des frais."}
        </Alerte>
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La grille des frais n'a pas pu être chargée."
          estVide={({ items }) => items.length === 0}
          vide={
            <EmptyState
              title="Aucun frais n'est encore défini pour cette année."
              description="Définissez les montants et les échéances avant de facturer."
              action={
                <Button asChild>
                  <Link href="/configuration/finances">Définir les frais</Link>
                </Button>
              }
            />
          }
        >
          {({ items }) => (
            <Parcours key={annee.id} anneeId={annee.id} frais={items} />
          )}
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
