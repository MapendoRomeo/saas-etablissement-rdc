"use client";

import * as React from "react";
import Link from "next/link";
import {
  ArrowLeftRight,
  CircleCheck,
  CircleX,
  Flag,
  LogOut,
  School,
  UserRound,
} from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import type { Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  DialogueAbandonner,
  DialogueChangerClasse,
  DialogueConfirmer,
  DialogueSortie,
  type Sortie,
} from "@/features/eleves/dialogues-inscription";
import { LECTURES_ELEVES, useClasses } from "@/features/eleves/donnees";
import {
  LIBELLES_STATUT_INSCRIPTION,
  enOptions,
  inscritsDans,
  pluriel,
} from "@/features/eleves/libelles";
import { LIGNES_DE_PERSONNES, Personne } from "@/features/eleves/personne";
import { StatutDeLInscription } from "@/features/eleves/section-inscriptions";
import type { LigneInscription } from "@/features/eleves/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import {
  useAnnee,
  usePermissions,
  type AnneeScolaire,
} from "@/lib/session";

const COLONNES: readonly Colonne<LigneInscription>[] = [
  {
    cle: "student",
    titre: "Élève",
    triable: true,
    rendu: (i) => <Personne nom={i.student.display_name} />,
  },
  {
    cle: "class",
    titre: "Classe",
    triable: true,
    rendu: (i) => i.class.display_name,
  },
  {
    cle: "matricule",
    titre: "Matricule",
    triable: true,
    secondaire: true,
    mobile: "masquee",
    className: "whitespace-nowrap tabular",
    rendu: (i) => <span className="text-texte-2">{i.student.matricule}</span>,
  },
  {
    cle: "number",
    titre: "Inscription",
    triable: true,
    mobile: "masquee",
    // Avant 1280 px, la place manque ; la fiche de l'élève donne ce numéro.
    className: "hidden whitespace-nowrap tabular xl:table-cell",
    rendu: (i) => <span className="text-texte-2">{i.number}</span>,
  },
  {
    cle: "enrollment_date",
    titre: "Date",
    triable: true,
    className: "tabular",
    mobile: "masquee",
    rendu: (i) => formatDate(i.enrollment_date),
  },
  {
    cle: "status",
    titre: "Statut",
    triable: true,
    mobile: "valeur",
    // Au téléphone, l'état normal se tait : la place va au nom.
    rendu: (i) => (
      <span className={i.status === "active" ? "max-md:sr-only" : undefined}>
        <StatutDeLInscription statut={i.status} />
      </span>
    ),
  },
];

export function ListeInscriptions() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const { classes } = useClasses();
  const [action, setAction] = React.useState<{
    type: "changer" | "confirmer" | "abandonner" | Sortie;
    inscription: LigneInscription;
  } | null>(null);
  const liste = useListe<LigneInscription>(annee ? "/enrollments" : null, {
    filtres: ["class_id", "status"],
    parametres: { year_id: annee?.id },
  });
  const [finAnnee, setFinAnnee] = React.useState(false);
  const fermer = () => setAction(null);

  if (!annee) {
    return (
      <CorpsPage>
        <EntetePage titre="Inscriptions" />
        <EmptyState
          title="Aucune année scolaire n'est ouverte."
          description="Les inscriptions se font dans une année scolaire et une classe."
          action={
            peut("academic.year.manage") ? (
              <Button asChild>
                <Link href="/configuration/annees">Ouvrir une année</Link>
              </Button>
            ) : undefined
          }
        />
      </CorpsPage>
    );
  }
  const inscrire =
    peut("student.create") && !lectureSeule ? (
      <Button asChild>
        <Link href="/eleves/nouveau">Inscrire un élève</Link>
      </Button>
    ) : null;
  return (
    <CorpsPage>
      <EntetePage
        titre="Inscriptions"
        precision={annee.name}
        contexte={[
          inscritsDans(classes),
          lectureSeule ? "année clôturée" : null,
        ]}
        actions={
          <>
            {peut("enrollment.create") ? (
              <Button asChild variant="secondary">
                <Link href="/eleves/inscriptions/lot">Réinscrire en lot</Link>
              </Button>
            ) : null}
            {inscrire}
            <MenuActions
              contour
              libelle="Autres actions sur les inscriptions"
              actions={[
                peut("enrollment.transfer") &&
                  !lectureSeule && {
                    libelle: "Changer de classe en lot",
                    icone: ArrowLeftRight,
                    href: "/eleves/inscriptions/lot?operation=changement",
                  },
                peut("enrollment.update") && {
                  libelle: "Terminer les inscriptions de l'année",
                  icone: Flag,
                  surChoix: () => setFinAnnee(true),
                },
              ]}
            />
          </>
        }
      />
      <TableauListe
        liste={liste}
        legende={`Inscriptions ${annee.name}`}
        entite={{ singulier: "inscription", pluriel: "inscriptions" }}
        recherche="Rechercher un élève"
        filtres={[
          {
            cle: "class_id",
            libelle: "Classe",
            options: classes.map((classe) => ({
              valeur: classe.id,
              libelle: classe.display_name,
            })),
          },
          {
            cle: "status",
            libelle: "Statut",
            options: enOptions(LIBELLES_STATUT_INSCRIPTION),
          },
        ]}
        className={LIGNES_DE_PERSONNES}
        cle={(inscription) => inscription.id}
        href={(inscription) => `/eleves/${inscription.student.id}`}
        colonnes={COLONNES}
        actions={(inscription) => {
          const enCours = inscription.status === "active" && !lectureSeule;
          const preinscription = inscription.status === "draft";
          const nom = inscription.student.display_name;
          return (
            <MenuActions
              libelle={`Actions pour ${nom}`}
              actions={[
                {
                  libelle: "Ouvrir la fiche",
                  icone: UserRound,
                  href: `/eleves/${inscription.student.id}`,
                },
                preinscription &&
                  !lectureSeule &&
                  peut("enrollment.create") && {
                    libelle: "Confirmer l'inscription",
                    icone: CircleCheck,
                    surChoix: () =>
                      setAction({ type: "confirmer", inscription }),
                  },
                preinscription &&
                  peut("enrollment.update") && {
                    libelle: "Abandonner la préinscription",
                    icone: CircleX,
                    surChoix: () =>
                      setAction({ type: "abandonner", inscription }),
                  },
                enCours &&
                  peut("enrollment.transfer") && {
                    libelle: "Changer de classe",
                    icone: ArrowLeftRight,
                    surChoix: () => setAction({ type: "changer", inscription }),
                  },
                enCours &&
                  peut("enrollment.transfer") && {
                    libelle: "Transférer vers une autre école",
                    icone: School,
                    surChoix: () =>
                      setAction({ type: "transfer", inscription }),
                  },
                enCours &&
                  peut("enrollment.update") && {
                    libelle: "Enregistrer un départ",
                    icone: LogOut,
                    surChoix: () =>
                      setAction({ type: "withdraw", inscription }),
                  },
                enCours &&
                  peut("enrollment.update") && {
                    libelle: "Terminer l'inscription",
                    icone: Flag,
                    surChoix: () =>
                      setAction({ type: "complete", inscription }),
                  },
              ]}
            />
          );
        }}
        vide={
          <EmptyState
            title={`Aucune inscription en ${annee.name}.`}
            description="Inscrivez un nouvel élève, ou réinscrivez en lot les élèves d'une classe."
            action={inscrire}
          />
        }
      />
      {action?.type === "changer" ? (
        <DialogueChangerClasse
          eleve={action.inscription.student}
          inscription={action.inscription}
          surFermeture={fermer}
        />
      ) : action?.type === "confirmer" ? (
        <DialogueConfirmer
          eleve={action.inscription.student}
          inscription={action.inscription}
          surFermeture={fermer}
        />
      ) : action?.type === "abandonner" ? (
        <DialogueAbandonner
          eleve={action.inscription.student}
          inscription={action.inscription}
          surFermeture={fermer}
        />
      ) : action ? (
        <DialogueSortie
          eleve={action.inscription.student}
          inscription={action.inscription}
          sortie={action.type}
          surFermeture={fermer}
        />
      ) : null}
      {finAnnee ? (
        <DialogueFinAnnee
          annee={annee}
          surFermeture={() => setFinAnnee(false)}
        />
      ) : null}
    </CorpsPage>
  );
}

/** Termine d'un coup toutes les inscriptions encore en cours de l'année. */
function DialogueFinAnnee({
  annee,
  surFermeture,
}: {
  annee: AnneeScolaire;
  surFermeture: () => void;
}) {
  const terminer = useEcriture<void, { count: number }>({
    chemin: "/enrollments/batch/complete",
    corps: () => ({ year_id: annee.id }),
    invalide: LECTURES_ELEVES,
    succes: ({ count }) =>
      count === 0
        ? "Aucune inscription n'était encore en cours."
        : `${pluriel(count, "inscription terminée", "inscriptions terminées")}.`,
    apresSucces: surFermeture,
  });
  return (
    <ConfirmDialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
      title={`Terminer les inscriptions ${annee.name} ?`}
      description={
        <>
          <p>
            Toutes les inscriptions encore en cours passent à « Terminée ». Les
            élèves restent actifs et pourront être réinscrits.
          </p>
          <p>
            À faire une fois l&apos;année finie : les enseignants n&apos;auront
            plus ces élèves dans leurs classes.
          </p>
        </>
      }
      confirmLabel="Terminer les inscriptions"
      loading={terminer.isPending}
      loadingLabel="Enregistrement…"
      error={terminer.error?.message}
      onConfirm={() => terminer.mutate()}
    />
  );
}
