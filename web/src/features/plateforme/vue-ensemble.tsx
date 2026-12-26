"use client";

/**
 * Tableau de bord de la plateforme (FR-SAAS-008 et 012, UC-SAS-006 et 009) : écoles,
 * élèves, comptes, abonnements, échéances, impayés et incidents. Des totaux ; une école
 * n'y est nommée que par son abonnement.
 */

import type { ReactNode } from "react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { Avancement } from "@/components/patterns/avancement";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  LigneListe,
  ListeGroupee,
} from "@/components/patterns/liste-groupee";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { STATUTS_ABONNEMENT, pluriel } from "@/features/abonnements/types";
import { CHEMIN_VUE, type VueEnsemble } from "@/features/plateforme/donnees";
import { StatutEcole } from "@/features/plateforme/statut-ecole";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant, formatNombre } from "@/lib/format";
import { useSession } from "@/lib/session";
import { accesAutorise } from "@/lib/navigation/plan";

/** Le programme de fond bat toutes les quinze secondes. */
const SILENCE_ANORMAL = 180;

/** « 12 minutes », « 3 heures », « 2 jours ». */
function duree(secondes: number): string {
  if (secondes < 3_600) {
    return pluriel(Math.max(1, Math.round(secondes / 60)), "minute", "minutes");
  }
  return secondes < 172_800
    ? pluriel(Math.round(secondes / 3_600), "heure", "heures")
    : pluriel(Math.round(secondes / 86_400), "jour", "jours");
}

const estArrete = ({ worker_silent_seconds: silence }: VueEnsemble["incidents"]) =>
  silence === null || silence > SILENCE_ANORMAL;

const enIncident = (incidents: VueEnsemble["incidents"]) =>
  estArrete(incidents) || incidents.abandoned_tasks > 0;

/** Ce qui ne marche pas, ou qu'il n'y a rien à signaler ; et ce que les écoles en savent. */
function Incidents({
  incidents,
  lien,
}: {
  incidents: VueEnsemble["incidents"];
  lien: Lien;
}) {
  const {
    abandoned_tasks: abandons,
    worker_silent_seconds: silence,
    last_message: message,
  } = incidents;
  const arrete = estArrete(incidents);
  return (
    <SectionPage
      titre="Incidents"
      actions={
        <LienTitre href={lien("/plateforme/messages")}>Messages aux écoles</LienTitre>
      }
    >
      {enIncident(incidents) ? null : (
        <p className="text-small text-texte-2">
          Aucun : les envois et les échéances fonctionnent, rien n&apos;a été
          abandonné depuis sept jours.
        </p>
      )}
      {arrete ? (
        <Alerte ton="danger" titre="Les envois et les échéances sont arrêtés.">
          {silence === null
            ? "Le programme qui les exécute n'a jamais démarré."
            : `Le programme qui les exécute ne répond plus depuis ${duree(silence)}.`}{" "}
          Prévenez l&apos;exploitation.
        </Alerte>
      ) : null}
      {abandons > 0 ? (
        <Alerte
          ton="attention"
          titre={`${pluriel(abandons, "envoi ou traitement abandonné", "envois ou traitements abandonnés")} depuis sept jours.`}
        >
          Un e-mail, un export ou l&apos;analyse d&apos;un document n&apos;a pas
          abouti après plusieurs essais, et ne repartira pas seul. L&apos;exploitation
          en lit la cause dans ses journaux ; l&apos;école refait ensuite son export ou
          son analyse.
        </Alerte>
      ) : null}
      {message ? (
        <p className="text-small text-texte-2">
          Dernier message aux écoles : «&nbsp;{message.title}&nbsp;», le{" "}
          {formatDate(message.created_at)}.
        </p>
      ) : null}
    </SectionPage>
  );
}

type Part = { libelle: string; nombre: number };

/** Une ligne par état, du plus fréquent dans la vie d'une école au plus rare. */
function Repartition({
  titre,
  parts,
  total,
}: {
  titre: string;
  parts: Part[];
  total: number;
}) {
  return (
    <SectionPage titre={titre} className="not-first:mt-0">
      <ul className="flex flex-col gap-4">
        {parts.map(({ libelle, nombre }) => (
          <li key={libelle} className="flex flex-col gap-1.5">
            <p className="flex items-baseline justify-between gap-3">
              <span className="text-small">{libelle}</span>
              <span className="text-headline font-semibold tabular">
                {formatNombre(nombre)}
              </span>
            </p>
            <Avancement
              fait={nombre}
              total={total}
              libelle={`${libelle} : ${nombre} sur ${total}`}
            />
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

/** Lien au bout d'un titre, absent pour qui n'ouvrirait pas la page. */
function LienTitre({ href, children }: { href?: string; children: ReactNode }) {
  if (!href) return null;
  return (
    <Link
      href={href}
      className="inline-flex min-h-11 items-center text-small font-semibold text-action underline-offset-4 hover:underline md:min-h-9"
    >
      {children}
    </Link>
  );
}

/** Rend le chemin si la session peut l'ouvrir. */
type Lien = (chemin: string) => string | undefined;

function Echeances({
  echeances,
  lien,
}: {
  echeances: VueEnsemble["due_30_days"];
  lien: Lien;
}) {
  const { items, total } = echeances;
  const abonnements = lien("/plateforme/abonnements");
  return (
    <SectionPage
      titre="Échéances des trente jours"
      aide={
        total > items.length
          ? `Les ${items.length} plus proches sur ${total}`
          : undefined
      }
      actions={<LienTitre href={abonnements}>Tous les abonnements</LienTitre>}
    >
      {items.length === 0 ? (
        <p className="text-small text-texte-2">
          Aucun abonnement n&apos;arrive à échéance.
        </p>
      ) : (
        <Tableau
          legende="Abonnements qui arrivent à échéance"
          lignes={items}
          cle={(ligne) => ligne.subscription_id}
          href={
            abonnements
              ? (ligne) => `${abonnements}/${ligne.subscription_id}`
              : undefined
          }
          colonnes={[
            {
              cle: "tenant",
              titre: "École",
              rendu: (ligne) => ligne.tenant.name,
            },
            {
              cle: "plan",
              titre: "Offre",
              secondaire: true,
              rendu: (ligne) => ligne.plan,
            },
            {
              cle: "suite",
              titre: "Ensuite",
              rendu: (ligne) =>
                ligne.closes ? (
                  <Statut ton="warning" icone={STATUTS_ABONNEMENT.trial.icone}>
                    {ligne.status === "past_due"
                      ? "Impayé : l'accès se ferme"
                      : "L'accès se ferme"}
                  </Statut>
                ) : (
                  "Se renouvelle"
                ),
            },
            {
              cle: "due_on",
              titre: "Échéance",
              alignement: "droite",
              mobile: "valeur",
              rendu: (ligne) => formatDate(ligne.due_on),
            },
          ]}
        />
      )}
    </SectionPage>
  );
}

function Impayes({
  lignes,
  lien,
}: {
  lignes: VueEnsemble["receivables"];
  lien: Lien;
}) {
  const factures = lien("/plateforme/factures");
  return (
    <SectionPage
      titre="Impayés"
      actions={
        <LienTitre href={factures && `${factures}?overdue=true`}>
          Factures en retard
        </LienTitre>
      }
    >
      {lignes.length === 0 ? (
        <p className="text-small text-texte-2">Toutes les factures sont réglées.</p>
      ) : (
        <Tableau
          legende="Sommes à recevoir, par devise"
          lignes={lignes}
          cle={(ligne) => ligne.currency}
          colonnes={[
            { cle: "currency", titre: "Devise", rendu: (l) => l.currency },
            {
              cle: "outstanding",
              titre: "À recevoir",
              alignement: "droite",
              mobile: "precision",
              rendu: (l) => formatMontant(l.outstanding_minor, l.currency),
            },
            {
              cle: "count",
              titre: "Factures en retard",
              alignement: "droite",
              mobile: "precision",
              rendu: (l) => formatNombre(l.overdue_count),
            },
            {
              cle: "overdue",
              titre: "En retard",
              alignement: "droite",
              mobile: "valeur",
              rendu: (l) => formatMontant(l.overdue_minor, l.currency),
            },
          ]}
        />
      )}
    </SectionPage>
  );
}

function Contenu({ vue }: { vue: VueEnsemble }) {
  const session = useSession();
  const { schools, subscriptions, accounts } = vue;
  const enCours =
    subscriptions.trial +
    subscriptions.active +
    subscriptions.past_due +
    subscriptions.suspended;
  const lien: Lien = (chemin) =>
    accesAutorise(chemin, session) ? chemin : undefined;
  const incidents = <Incidents incidents={vue.incidents} lien={lien} />;
  // Une panne passe avant les chiffres ; son absence se lit à la fin.
  const enPanne = enIncident(vue.incidents);
  return (
    <>
      {enPanne ? incidents : null}
      <ChiffresCles
        chiffres={[
          {
            libelle: "Écoles ouvertes",
            valeur: formatNombre(schools.active),
            contexte: `sur ${pluriel(schools.total, "école créée", "écoles créées")}`,
            href: lien("/plateforme/etablissements"),
          },
          {
            libelle: "Élèves inscrits",
            valeur: formatNombre(vue.active_students),
            contexte: "cette année, dans les écoles ouvertes",
          },
          {
            libelle: "Comptes actifs",
            valeur: formatNombre(accounts.active),
            contexte: `dont ${formatNombre(accounts.seen_30_days)} connectés depuis 30 jours`,
          },
          {
            libelle: "Abonnements en cours",
            valeur: formatNombre(enCours),
            contexte: `${pluriel(subscriptions.without, "école sans abonnement", "écoles sans abonnement")}`,
            href: lien("/plateforme/abonnements"),
          },
        ]}
      />
      <div className="mt-3 grid gap-x-12 gap-y-8 lg:grid-cols-2">
        <Repartition
          titre="Écoles par état"
          total={schools.total}
          parts={[
            { libelle: "Ouvertes", nombre: schools.active },
            { libelle: "En configuration", nombre: schools.configuration },
            { libelle: "Suspendues", nombre: schools.suspended },
            { libelle: "Archivées", nombre: schools.archived },
          ]}
        />
        <Repartition
          titre="Abonnements par état"
          total={enCours}
          parts={[
            { libelle: "Actifs", nombre: subscriptions.active },
            { libelle: "À l'essai", nombre: subscriptions.trial },
            { libelle: "En retard", nombre: subscriptions.past_due },
            { libelle: "Suspendus", nombre: subscriptions.suspended },
          ]}
        />
      </div>
      <Echeances echeances={vue.due_30_days} lien={lien} />
      <Impayes lignes={vue.receivables} lien={lien} />
      {vue.recent_schools.length > 0 ? (
        <ListeGroupee titre="Dernières écoles créées">
          {vue.recent_schools.map((ecole) => (
            <LigneListe
              key={ecole.id}
              titre={ecole.name}
              detail={`Créée le ${formatDate(ecole.created_at)}`}
              valeur={<StatutEcole statut={ecole.status} />}
              href={lien(`/plateforme/etablissements/${ecole.id}`)}
            />
          ))}
        </ListeGroupee>
      ) : null}
      {enPanne ? null : incidents}
    </>
  );
}

export function EcranVueEnsemble() {
  const lecture = useLecture<VueEnsemble>(CHEMIN_VUE);
  return (
    <CorpsPage>
      <EntetePage titre="Tableau de bord" contexte="Toutes les écoles réunies" />
      <EtatLecture
        lecture={lecture}
        titreErreur="Le tableau de bord n'a pas pu être chargé."
      >
        {(vue) => <Contenu vue={vue} />}
      </EtatLecture>
    </CorpsPage>
  );
}
