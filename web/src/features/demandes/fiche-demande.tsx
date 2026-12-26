"use client";

/**
 * Fiche d'une demande d'inscription (UC-SAS-002, UX-PLT-03) : ce qui a été déclaré, ce
 * qui lui ressemble déjà, et trois gestes. Chacun demande une identité confirmée et
 * prévient le demandeur ; une demande acceptée ou refusée ne change plus.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { CirclePause, CircleX } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  CHEMIN_DEMANDES,
  CONSERVATION_JOURS,
  libelleNiveaux,
  type Demande,
  type DoublonProbable,
} from "@/features/demandes/donnees";
import { STATUTS_DEMANDE } from "@/features/demandes/ecran-demandes";
import { EtablissementCree } from "@/features/plateforme/etablissement-cree";
import { libelleStatutTenant } from "@/features/plateforme/messages-plateforme";
import type {
  InvitationAdminInitial,
  TenantProvisionne,
} from "@/lib/api/plateforme";
import {
  ErreurApi,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import { formatDate, formatDateHeure, formatNombre } from "@/lib/format";
import { usePermissions } from "@/lib/session";

type Geste = "accept" | "hold" | "refuse";

type Tranchee = { application: Demande; email_sent: boolean };
type Acceptee = Tranchee & {
  tenant: TenantProvisionne;
  invitation: InvitationAdminInitial;
  invitation_email_sent: boolean;
};

const schemaMotif = z.object({
  reason: z
    .string()
    .trim()
    .min(5, "Indiquez le motif, en 5 caractères au moins.")
    .max(500, "500 caractères au maximum."),
});

const schemaAcceptation = z.object({
  domain: texteRequis("Indiquez le domaine de l'école.", 253),
  code: texteOptionnel(63),
});

const MOTIVES: Record<
  "hold" | "refuse",
  { titre: string; consequence: string; bouton: string; succes: string }
> = {
  hold: {
    titre: "Mettre en attente",
    consequence: `Dites ce qui manque : le responsable le lit dans son e-mail et y répond en un geste. La demande revient alors parmi celles à traiter. Sans réponse, elle s'efface après ${CONSERVATION_JOURS} jours.`,
    bouton: "Mettre en attente",
    succes: "Demande mise en attente.",
  },
  refuse: {
    titre: "Refuser la demande",
    consequence:
      "Cette décision ne change plus. Le responsable en lit le motif dans son e-mail et sur sa page de suivi.",
    bouton: "Refuser la demande",
    succes: "Demande refusée.",
  },
};

/** Une décision prise ailleurs entre-temps : la fiche est relue avant de le dire. */
function useDecision() {
  const invalider = useInvalider();
  const { executer, dialogue } = useConfirmationIdentite(
    "platform.application",
    "Pour décider d'une inscription, confirmez que c'est bien vous.",
  );
  const decider = React.useCallback(
    async <T,>(appel: () => Promise<T>): Promise<T> => {
      try {
        return await executer(appel);
      } catch (erreur) {
        if (erreur instanceof ErreurApi && erreur.statut === 409) {
          await invalider(CHEMIN_DEMANDES);
        }
        throw erreur;
      }
    },
    [executer, invalider],
  );
  return { decider, dialogue };
}

type ProprietesGeste<R> = {
  demande: Demande;
  decider: <T>(appel: () => Promise<T>) => Promise<T>;
  surFin: () => void;
  surReponse: (reponse: R) => void;
};

function FormulaireMotif({
  demande,
  geste,
  decider,
  surFin,
  surReponse,
}: ProprietesGeste<Tranchee> & { geste: "hold" | "refuse" }) {
  const { consequence, bouton, succes } = MOTIVES[geste];
  const formulaire = useFormulaire({
    schema: schemaMotif,
    valeurs: { reason: "" },
  });
  const trancher = useEcriture<{ reason: string }, Tranchee>({
    chemin: `${CHEMIN_DEMANDES}/${demande.id}/${geste}`,
    corps: ({ reason }) => ({ reason, version: demande.version }),
    invalide: [CHEMIN_DEMANDES],
    succes,
    apresSucces: surReponse,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => decider(() => trancher.mutateAsync(saisie))}
    >
      <p className="text-small text-texte-2">{consequence}</p>
      <ChampZoneTexte nom="reason" libelle="Motif" lignes={4} maxLength={500} />
      <ActionsFormulaire libelle={bouton} surAnnulation={surFin} />
    </Formulaire>
  );
}

function FormulaireAcceptation({
  demande,
  decider,
  surFin,
  surReponse,
}: ProprietesGeste<Acceptee>) {
  const formulaire = useFormulaire({
    schema: schemaAcceptation,
    valeurs: { domain: "", code: "" },
  });
  const accepter = useEcriture<z.output<typeof schemaAcceptation>, Acceptee>({
    chemin: `${CHEMIN_DEMANDES}/${demande.id}/accept`,
    corps: (saisie) => ({ ...saisie, version: demande.version }),
    invalide: [CHEMIN_DEMANDES, "/platform/tenants"],
    succes: "Demande acceptée, école créée.",
    apresSucces: surReponse,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => decider(() => accepter.mutateAsync(saisie))}
    >
      <p className="text-small text-texte-2">
        L&apos;école est créée et {demande.contact_name} reçoit à{" "}
        <span className="font-medium break-words text-texte-1">
          {demande.contact_email}
        </span>{" "}
        l&apos;invitation de son premier administrateur.
      </p>
      <ChampTexte
        nom="domain"
        libelle="Domaine"
        inputMode="url"
        maxLength={253}
        placeholder="ecole-exemple.cd"
        aide="Un seul par école. La demande ne le donne pas."
      />
      <ChampTexte
        nom="code"
        libelle="Code"
        maxLength={63}
        facultatif
        aide="Laissez vide pour le tirer du nom de l'école."
      />
      <ActionsFormulaire
        libelle="Accepter et créer l'école"
        libelleEnCours="Création…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

/** Ce que la personne a ajouté, puis ce qu'elle a répondu aux mises en attente. */
function Reponses({ demande: { message, exchanges } }: { demande: Demande }) {
  if (!message && exchanges.length === 0) return null;
  return (
    <SectionPage titre="Ce que dit le responsable">
      <ListeDefinitions
        elements={[
          ...(message
            ? [
                {
                  libelle: "À la demande",
                  valeur: <p className="whitespace-pre-line">{message}</p>,
                },
              ]
            : []),
          ...exchanges.map(({ question, answer, answered_at }) => ({
            libelle: `Réponse du ${formatDateHeure(answered_at)}`,
            valeur: (
              <>
                <p className="font-normal whitespace-pre-line text-texte-2">{question}</p>
                <p className="whitespace-pre-line">{answer}</p>
              </>
            ),
          })),
        ]}
      />
    </SectionPage>
  );
}

const lienEcole = (id: string) => `/plateforme/etablissements/${id}`;

function Doublons({ doublons }: { doublons: readonly DoublonProbable[] }) {
  if (doublons.length === 0) return null;
  return (
    <Alerte ton="attention" titre="Doublon probable">
      <ul className="flex flex-col gap-1 pt-1">
        {doublons.map((doublon) => {
          const ecole = doublon.kind === "school";
          const statut = ecole
            ? libelleStatutTenant(doublon.status)
            : STATUTS_DEMANDE[doublon.status as Demande["status"]].libelle;
          const memes = [
            doublon.same_name && "même nom",
            doublon.same_email && "même adresse e-mail",
          ].filter(Boolean);
          return (
            <li key={doublon.id}>
              {ecole ? "Établissement" : "Demande"}{" "}
              <Link
                href={
                  ecole ? lienEcole(doublon.id) : `/plateforme/demandes/${doublon.id}`
                }
                className="font-semibold text-action underline underline-offset-3"
              >
                {doublon.name}
              </Link>{" "}
              ({statut.toLowerCase()}) : {memes.join(" et ")}.
            </li>
          );
        })}
      </ul>
    </Alerte>
  );
}

function Contenu({ demande }: { demande: Demande }) {
  const { peut } = usePermissions();
  const router = useRouter();
  const [geste, setGeste] = React.useState<Geste | null>(null);
  const [creee, setCreee] = React.useState<Acceptee | null>(null);
  const [nonPrevenu, setNonPrevenu] = React.useState(false);
  const { decider, dialogue } = useDecision();
  const fermer = () => setGeste(null);
  const { libelle, ton, icone } = STATUTS_DEMANDE[demande.status];
  const ouverte = demande.status === "received" || demande.status === "on_hold";

  function noter({ email_sent }: Tranchee) {
    setNonPrevenu(!email_sent);
    fermer();
  }

  return (
    <>
      <EntetePage
        titre={demande.school_name}
        contexte={[
          <span key="reference" className="tabular">
            {demande.reference}
          </span>,
          `Reçue le ${formatDate(demande.submitted_at)}`,
          <StatusBadge key="statut" tone={ton} icon={icone}>
            {libelle}
          </StatusBadge>,
        ]}
        actions={
          ouverte && peut("saas.tenant.approve") ? (
            <>
              <Button onClick={() => setGeste("accept")}>Accepter</Button>
              <MenuActions
                contour
                libelle="Autres décisions"
                actions={[
                  {
                    libelle: "Mettre en attente",
                    icone: CirclePause,
                    surChoix: () => setGeste("hold"),
                  },
                  {
                    libelle: "Refuser",
                    icone: CircleX,
                    destructive: true,
                    surChoix: () => setGeste("refuse"),
                  },
                ]}
              />
            </>
          ) : null
        }
      />
      {nonPrevenu ? (
        <Alerte
          ton="danger"
          titre={`L'e-mail n'a pas pu partir à ${demande.contact_email}.`}
        >
          La décision est enregistrée. Prévenez {demande.contact_name} au{" "}
          {demande.contact_phone}.
        </Alerte>
      ) : null}
      {creee ? (
        <EtablissementCree
          tenant={creee.tenant}
          invitation={creee.invitation}
          emailSent={creee.invitation_email_sent}
          surAutre={() => router.push("/plateforme/etablissements/nouveau")}
        />
      ) : null}
      <Doublons doublons={demande.possible_duplicates} />
      {demande.decided_at ? (
        <SectionPage titre="Décision">
          <ListeDefinitions
            elements={[
              {
                libelle: "Décision",
                valeur: `${libelle}, le ${formatDateHeure(demande.decided_at)}`,
              },
              { libelle: "Par", valeur: demande.decided_by?.label },
              ...(demande.decision_reason
                ? [
                    {
                      libelle: "Motif",
                      valeur: (
                        <p className="whitespace-pre-line">{demande.decision_reason}</p>
                      ),
                    },
                  ]
                : []),
              ...(demande.tenant_id
                ? [
                    {
                      libelle: "École",
                      valeur: (
                        <Link
                          href={lienEcole(demande.tenant_id)}
                          className="font-semibold text-action underline-offset-3 hover:underline"
                        >
                          Voir l&apos;établissement
                        </Link>
                      ),
                    },
                  ]
                : []),
              ...(demande.erased_on
                ? [
                    {
                      libelle: "Effacement",
                      valeur: `${demande.status === "on_hold" ? "Sans réponse, cette" : "Cette"} demande s'efface le ${formatDate(demande.erased_on)}.`,
                    },
                  ]
                : []),
            ]}
          />
        </SectionPage>
      ) : null}
      <Reponses demande={demande} />
      <SectionPage titre="École">
        <ListeDefinitions
          elements={[
            { libelle: "Niveaux", valeur: libelleNiveaux(demande.levels) },
            {
              libelle: "Élèves, environ",
              valeur: formatNombre(demande.student_estimate),
            },
            {
              libelle: "Ville, province",
              valeur: `${demande.city}, ${demande.province}`,
            },
            { libelle: "Adresse", valeur: demande.address },
          ]}
        />
      </SectionPage>
      <SectionPage titre="Responsable">
        <ListeDefinitions
          elements={[
            { libelle: "Nom", valeur: demande.contact_name },
            { libelle: "Fonction", valeur: demande.contact_role },
            {
              libelle: "E-mail",
              valeur: (
                <a
                  href={`mailto:${demande.contact_email}`}
                  className="text-action underline-offset-3 hover:underline"
                >
                  {demande.contact_email}
                </a>
              ),
            },
            {
              libelle: "Téléphone",
              valeur: (
                <a
                  href={`tel:${demande.contact_phone.replace(/[^\d+]/g, "")}`}
                  className="text-action underline-offset-3 hover:underline"
                >
                  {demande.contact_phone}
                </a>
              ),
            },
          ]}
        />
      </SectionPage>
      <Sheet open={geste !== null} onOpenChange={(ouvert) => !ouvert && fermer()}>
        <SheetContent
          titre={
            geste === "hold" || geste === "refuse"
              ? MOTIVES[geste].titre
              : "Accepter la demande"
          }
          description={`${demande.school_name}, ${demande.reference}`}
        >
          {geste === "accept" ? (
            <FormulaireAcceptation
              demande={demande}
              decider={decider}
              surFin={fermer}
              surReponse={(reponse) => {
                setCreee(reponse);
                noter(reponse);
              }}
            />
          ) : geste ? (
            <FormulaireMotif
              key={geste}
              geste={geste}
              demande={demande}
              decider={decider}
              surFin={fermer}
              surReponse={noter}
            />
          ) : null}
        </SheetContent>
      </Sheet>
      {dialogue}
    </>
  );
}

export function FicheDemande({ id }: { id: string }) {
  const lecture = useLecture<Demande>(`${CHEMIN_DEMANDES}/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Demande d'inscription" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="La demande n'a pas pu être chargée."
      >
        {(demande) => <Contenu demande={demande} />}
      </EtatLecture>
    </CorpsPage>
  );
}
