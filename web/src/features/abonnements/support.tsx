"use client";

/** Accès support, côté plateforme (UX-PLT-08) : demandes et diagnostic. */

import * as React from "react";
import { Plus, RefreshCw } from "lucide-react";
import Link from "next/link";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { EchecEcriture } from "@/features/abonnements/echec-ecriture";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  STATUTS_ACCES,
  formatDuree,
  type AccesSupport,
  type EtablissementResume,
} from "@/features/abonnements/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure, formatTime } from "@/lib/format";

export const CHEMIN_SUPPORT = "/platform/support";

const DUREES = [30, 60, 120, 240, 480];

/** Celles que la plateforme accepte ; au moins une, même sous la demi-heure. */
export function dureesAdmises(plafond: number): number[] {
  const admises = DUREES.filter((minutes) => minutes <= plafond);
  return admises.length > 0 ? admises : [plafond];
}

const schemaDemande = z.object({
  tenant_id: choixRequis("Choisissez l'établissement."),
  ticket: texteRequis("Indiquez le numéro du ticket.", 60),
  reason: z
    .string()
    .trim()
    .min(10, "Expliquez le besoin, en 10 caractères au moins.")
    .max(500, "500 caractères au maximum."),
  duration_minutes: choixRequis("Choisissez la durée."),
});

function FormulaireDemande({
  plafond,
  surFin,
}: {
  /** Durée la plus longue, réglée dans les paramètres de la plateforme. */
  plafond: number;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaDemande,
    valeurs: { tenant_id: "", ticket: "", reason: "", duration_minutes: "" },
  });
  const demander = useEcriture<z.output<typeof schemaDemande>, AccesSupport>({
    chemin: CHEMIN_SUPPORT,
    corps: ({ duration_minutes, ...saisie }) => ({
      ...saisie,
      duration_minutes: Number(duration_minutes),
    }),
    invalide: [CHEMIN_SUPPORT],
    succes: "Demande envoyée à l'établissement.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={demander.mutateAsync}>
      <p className="text-small text-texte-2">
        L&apos;établissement est prévenu et décide. L&apos;accès est en lecture
        seule ; chaque consultation est inscrite dans son journal.
      </p>
      <ChampRecherche<EtablissementResume>
        nom="tenant_id"
        libelle="Établissement"
        chemin="/platform/tenants"
        parametres={{ status: "active" }}
        cleDe={(etablissement) => etablissement.id}
        libelleDe={(etablissement) => etablissement.name}
        detailDe={(etablissement) => etablissement.code}
      />
      <ChampTexte nom="ticket" libelle="Ticket" maxLength={60} />
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide="L'établissement le lit avant de décider."
      />
      <ChampSegmente
        nom="duration_minutes"
        libelle="Durée"
        segments={dureesAdmises(plafond).map((minutes) => ({
          valeur: String(minutes),
          libelle: minutes < 60 ? `${minutes} min` : `${minutes / 60} h`,
        }))}
      />
      <ActionsFormulaire
        libelle="Envoyer la demande"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function StatutAcces({ acces }: { acces: AccesSupport }) {
  const { libelle, ton, icone } = STATUTS_ACCES[acces.status];
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

/** Repère de temps le plus utile selon l'état de l'accès. */
export function repereAcces(acces: AccesSupport): string {
  if (acces.status === "active" && acces.expires_at) {
    return `Jusqu'au ${formatDateHeure(acces.expires_at)}`;
  }
  if (acces.status === "requested") {
    return `Demandé le ${formatDate(acces.requested_at)}`;
  }
  const fin = acces.revoked_at ?? acces.expires_at ?? acces.decided_at;
  return fin ? formatDateHeure(fin) : "Sans réponse";
}

/** Fin anticipée par l'agent, avec confirmation. */
function useCloture() {
  const [cible, setCible] = React.useState<AccesSupport | null>(null);
  const cloturer = useEcriture<AccesSupport, AccesSupport>({
    chemin: (acces) => `${CHEMIN_SUPPORT}/${acces.id}/close`,
    corps: () => undefined,
    invalide: [CHEMIN_SUPPORT],
    succes: "Accès terminé.",
    apresSucces: () => setCible(null),
  });
  const enAttente = cible?.status === "requested";
  const dialogue = (
    <ConfirmDialog
      open={cible !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) setCible(null);
      }}
      title={enAttente ? "Retirer la demande ?" : "Terminer l'accès ?"}
      description={
        enAttente
          ? "L'établissement ne pourra plus l'autoriser. Vous pourrez en faire une autre."
          : "Vous ne pourrez plus consulter cet établissement sans une nouvelle autorisation."
      }
      confirmLabel={enAttente ? "Retirer la demande" : "Terminer l'accès"}
      loading={cloturer.isPending}
      error={cloturer.error?.message}
      onConfirm={() => cible && cloturer.mutate(cible)}
    />
  );
  return { dialogue, terminer: setCible };
}

const schemaDeblocage = z.object({
  email: z.string().trim().min(1, "Indiquez l'adresse du compte.").max(254),
  reason: z
    .string()
    .trim()
    .min(5, "Indiquez le motif, en 5 caractères au moins.")
    .max(500, "500 caractères au maximum."),
});

type Deblocage = { email_sent: boolean; expires_at: string };

/**
 * Une personne n'a plus ni téléphone ni code de secours (US-02-08). Le support ne
 * retire rien : il autorise un remplacement, et un lien part à l'adresse du compte.
 */
function CompteBloque() {
  const [ouvert, setOuvert] = React.useState(false);
  const [issue, setIssue] = React.useState<
    (Deblocage & { email: string }) | null
  >(null);
  const formulaire = useFormulaire({
    schema: schemaDeblocage,
    valeurs: { email: "", reason: "" },
  });
  const autoriser = useEcriture<z.output<typeof schemaDeblocage>, Deblocage>({
    chemin: "/platform/accounts/mfa-replacement",
    apresSucces: (reponse, { email }) => {
      setIssue({ ...reponse, email });
      setOuvert(false);
      formulaire.reset();
    },
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "platform.mfa_replacement",
    "Pour envoyer ce lien, confirmez que c'est bien vous.",
  );
  return (
    <SectionPage
      titre="Compte bloqué"
      aide="Une personne n'a plus ni téléphone ni code de secours : autorisez-la à activer un nouveau second facteur."
      actions={
        <Button
          variant="secondary"
          onClick={() => {
            setIssue(null);
            setOuvert(true);
          }}
        >
          Débloquer un compte
        </Button>
      }
    >
      {issue ? (
        issue.email_sent ? (
          <Alerte ton="succes" titre={`Lien envoyé à ${issue.email}.`}>
            Il est valable jusqu&apos;à {formatTime(issue.expires_at)} et ne sert
            qu&apos;une fois. L&apos;ancien second facteur reste en place
            jusque-là.
          </Alerte>
        ) : (
          <Alerte
            ton="danger"
            titre={`Le lien n'a pas pu partir à ${issue.email}.`}
          >
            Vérifiez l&apos;envoi des e-mails, puis recommencez.
          </Alerte>
        )
      ) : null}
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent
          titre="Débloquer un compte"
          description="Son mot de passe lui sera demandé. S'il est oublié aussi, il se change d'abord : un nouveau mot de passe annule ce lien."
        >
          <Formulaire
            formulaire={formulaire}
            surEnvoi={(saisie) =>
              executer(() => autoriser.mutateAsync(saisie))
            }
          >
            <Alerte ton="attention" titre="Vérifiez d'abord son identité.">
              Par un autre canal que l&apos;e-mail : appelez un numéro déjà
              connu, ou la direction de son établissement.
            </Alerte>
            <ChampTexte
              nom="email"
              libelle="Adresse exacte du compte"
              type="email"
              maxLength={254}
            />
            <ChampZoneTexte
              nom="reason"
              libelle="Motif"
              lignes={3}
              aide="Chaque établissement de cette personne le lira dans son journal."
            />
            <ActionsFormulaire
              libelle="Envoyer le lien"
              libelleEnCours="Envoi…"
              surAnnulation={() => setOuvert(false)}
            />
          </Formulaire>
        </SheetContent>
      </Sheet>
      {dialogue}
    </SectionPage>
  );
}

export function EcranSupport() {
  const [ouvert, setOuvert] = React.useState(false);
  const { dialogue, terminer } = useCloture();
  const liste = useListe<AccesSupport>(CHEMIN_SUPPORT, { filtres: ["status"] });
  const plafond =
    (liste.lecture.data as { max_duration_minutes?: number } | undefined)
      ?.max_duration_minutes ?? DUREES.at(-1)!;
  const demander = (
    <Button onClick={() => setOuvert(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Demander un accès
    </Button>
  );
  const vide = liste.lecture.data?.total === 0 && !liste.filtree;
  return (
    <CorpsPage>
      <EntetePage
        titre="Accès support"
        contexte="Un accès n'existe que si l'établissement l'autorise."
        // Tant que la liste charge, la place du bouton n'est pas connue : s'il
        // se déplaçait sous le pointeur, le clic serait perdu.
        actions={liste.lecture.isPending || vide ? null : demander}
      />
      <TableauListe
        liste={liste}
        legende="Accès support"
        entite={{ singulier: "accès", pluriel: "accès" }}
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: Object.entries(STATUTS_ACCES).map(
              ([valeur, { libelle }]) => ({ valeur, libelle }),
            ),
          },
        ]}
        cle={(acces) => acces.id}
        colonnes={[
          {
            cle: "tenant",
            titre: "Établissement",
            rendu: (acces) => (
              <span className="flex items-center gap-3">
                <Initiales nom={acces.tenant.name} />
                <span className="min-w-0 font-semibold text-texte-1">
                  {acces.tenant.name}
                </span>
              </span>
            ),
          },
          {
            cle: "ticket",
            titre: "Ticket",
            className: "whitespace-nowrap",
            rendu: (acces) => acces.ticket,
          },
          {
            cle: "agent",
            titre: "Agent",
            secondaire: true,
            mobile: "masquee",
            rendu: (acces) => acces.agent.label,
          },
          {
            cle: "duration",
            titre: "Durée",
            secondaire: true,
            mobile: "precision",
            className: "whitespace-nowrap",
            rendu: (acces) => formatDuree(acces.duration_minutes),
          },
          { cle: "repere", titre: "Date", rendu: repereAcces },
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (acces) => <StatutAcces acces={acces} />,
          },
        ]}
        actions={(acces) => {
          if (!acces.mine) return null;
          if (acces.status === "active") {
            return (
              <Button variant="ghost" asChild>
                <Link href={`/plateforme/support/${acces.id}`}>
                  Ouvrir le diagnostic
                </Link>
              </Button>
            );
          }
          return acces.status === "requested" ? (
            <Button variant="ghost" onClick={() => terminer(acces)}>
              Retirer
            </Button>
          ) : null;
        }}
        vide={
          <EmptyState
            title="Aucun accès support n'a été demandé."
            description="Demandez un accès pour aider un établissement qui signale un problème."
            action={demander}
          />
        }
      />
      <CompteBloque />
      {dialogue}
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Demander un accès support">
          <FormulaireDemande plafond={plafond} surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}

export type Diagnostic = {
  access: AccesSupport;
  diagnostic: {
    establishment: {
      name: string;
      status: string;
      base_currency: string;
      timezone: string;
    };
    active_year: { name: string; start_date: string; end_date: string } | null;
    periods: { name: string; status: string }[];
    counts: Record<
      | "classes"
      | "students"
      | "enrollments"
      | "teachers"
      | "subjects"
      | "fees"
      | "members"
      | "pending_invitations",
      number
    >;
    signals: Record<
      "expired_invitations" | "failed_exports" | "quarantined_documents",
      number
    >;
    recent_activity: {
      action: string;
      resource_type: string;
      request_id: string | null;
      created_at: string;
    }[];
  };
};

const STATUTS_PERIODE: Record<string, string> = {
  planned: "planifiée",
  open: "ouverte",
  closed: "clôturée",
  locked: "verrouillée",
  published: "publiée",
};

/**
 * Diagnostic d'un établissement pendant un accès autorisé. Chaque lecture est
 * inscrite dans le journal de l'école : elle n'est donc jamais relancée sans
 * que l'agent le demande.
 */
export function DiagnosticSupport({ id }: { id: string }) {
  const lecture = useLecture<Diagnostic>(`${CHEMIN_SUPPORT}/${id}/diagnostic`, {
    fraicheur: Number.POSITIVE_INFINITY,
  });
  const { dialogue, terminer } = useCloture();
  const acces = lecture.data?.access;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre={acces ? `Diagnostic de ${acces.tenant.name}` : "Diagnostic"}
        contexte={acces ? [`Ticket ${acces.ticket}`, "Lecture seule"] : undefined}
        parent={{ href: "/plateforme/support", libelle: "Accès support" }}
        actions={
          acces ? (
            <>
              <Button
                variant="secondary"
                loading={lecture.isFetching}
                loadingText="Lecture…"
                onClick={() => void lecture.refetch()}
              >
                <RefreshCw aria-hidden="true" className="size-4.5" />
                Actualiser
              </Button>
              <Button variant="secondary" onClick={() => terminer(acces)}>
                Terminer l&apos;accès
              </Button>
            </>
          ) : null
        }
      />
      {acces?.expires_at ? (
        <Alerte
          ton="attention"
          titre={`Mode support, jusqu'à ${formatTime(acces.expires_at)}.`}
        >
          Consultation n° {acces.use_count}, inscrite dans le journal de
          l&apos;établissement, qui peut révoquer cet accès à tout moment.
        </Alerte>
      ) : null}
      <EchecEcriture erreur={lecture.data ? lecture.error : null} />
      <EtatLecture
        lecture={lecture}
        titreErreur="Le diagnostic n'est pas accessible."
      >
        {({ diagnostic }) => (
          <>
            <ChiffresCles
              chiffres={[
                {
                  libelle: "Élèves",
                  valeur: diagnostic.counts.students,
                  contexte: `${diagnostic.counts.enrollments} inscriptions actives`,
                },
                {
                  libelle: "Classes",
                  valeur: diagnostic.counts.classes,
                  contexte: `${diagnostic.counts.subjects} matières`,
                },
                {
                  libelle: "Utilisateurs",
                  valeur: diagnostic.counts.members,
                  contexte: `${diagnostic.counts.teachers} enseignants`,
                },
              ]}
            />
            <SectionPage titre="Configuration">
              <ListeDefinitions
                elements={[
                  {
                    libelle: "Année active",
                    valeur: diagnostic.active_year
                      ? `${diagnostic.active_year.name}, du ${formatDate(diagnostic.active_year.start_date)} au ${formatDate(diagnostic.active_year.end_date)}`
                      : "Aucune",
                  },
                  {
                    libelle: "Périodes",
                    valeur:
                      diagnostic.periods
                        .map(
                          ({ name, status }) =>
                            `${name} (${STATUTS_PERIODE[status] ?? status})`,
                        )
                        .join(", ") || "Aucune",
                  },
                  {
                    libelle: "Frais actifs",
                    valeur: diagnostic.counts.fees,
                  },
                  {
                    libelle: "Devise, fuseau",
                    valeur: `${diagnostic.establishment.base_currency}, ${diagnostic.establishment.timezone}`,
                  },
                ]}
              />
            </SectionPage>
            <SectionPage titre="Points à vérifier">
              <ListeDefinitions
                elements={[
                  {
                    libelle: "Invitations expirées",
                    valeur: diagnostic.signals.expired_invitations,
                  },
                  {
                    libelle: "Exports échoués",
                    valeur: diagnostic.signals.failed_exports,
                  },
                  {
                    libelle: "Documents bloqués",
                    valeur: diagnostic.signals.quarantined_documents,
                  },
                ]}
              />
            </SectionPage>
            <SectionPage
              titre="Activité récente"
              aide="Les 25 dernières opérations tracées, sans auteur ni contenu. La référence retrouve l'incident dans les journaux techniques."
            >
              <Tableau
                legende="Activité récente de l'établissement"
                dense
                lignes={diagnostic.recent_activity.map((ligne, index) => ({
                  ...ligne,
                  cle: `${ligne.created_at}-${index}`,
                }))}
                cle={(ligne) => ligne.cle}
                colonnes={[
                  {
                    cle: "action",
                    titre: "Opération",
                    rendu: (ligne) => (
                      <span className="font-mono">{ligne.action}</span>
                    ),
                  },
                  {
                    cle: "request_id",
                    titre: "Référence",
                    rendu: (ligne) => (
                      <span className="font-mono break-all">
                        {ligne.request_id ?? "—"}
                      </span>
                    ),
                  },
                  {
                    cle: "date",
                    titre: "Date",
                    mobile: "valeur",
                    rendu: (ligne) => formatDateHeure(ligne.created_at),
                  },
                ]}
              />
            </SectionPage>
          </>
        )}
      </EtatLecture>
      {dialogue}
    </CorpsPage>
  );
}
