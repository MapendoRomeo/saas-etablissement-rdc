"use client";

/** Cours, classes et charge horaire d'un enseignant (US-08-06). */

import * as React from "react";
import Link from "next/link";
import { CircleSlash, TriangleAlert } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { Avancement } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { NomMatiere } from "@/features/academic/couleurs";
import { heures, pluriel } from "@/features/personnel/libelles";
import type { Charge } from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDecimal } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";

type Retrait = {
  genre: "courses" | "homeroom";
  id: string;
  /** « Mathématiques en 1re A » */
  libelle: string;
};

function Bilan({ charge }: { charge: Charge }) {
  const { assigned_hours, contract_hours, balance, scheduled_slots } = charge;
  const ecart = Math.abs(Number(charge.difference_hours ?? 0));
  const comparaison = {
    unknown: charge.has_contract
      ? "Le contrat ne précise pas d'heures."
      : "Aucun contrat en vigueur à comparer.",
    balanced: "Conforme au contrat.",
    under: `${formatDecimal(ecart, 1)} h de moins que le contrat.`,
    over: `${formatDecimal(ecart, 1)} h de plus que le contrat.`,
  }[balance];
  return (
    <div className="flex flex-col gap-2 rounded-xl bg-structure p-5 text-small">
      <div className="flex flex-wrap items-baseline gap-x-3">
        <span className="text-display font-semibold tabular">
          {heures(assigned_hours)}
        </span>
        <span className="text-texte-2">
          confiées par semaine
          {contract_hours !== null
            ? `, ${heures(contract_hours)} au contrat`
            : ""}
        </span>
      </div>
      {contract_hours !== null ? (
        <Avancement
          fait={Number(assigned_hours)}
          total={Number(contract_hours)}
          libelle={`${heures(assigned_hours)} sur ${heures(contract_hours)}`}
          className="text-action"
        />
      ) : null}
      {balance === "over" ? (
        <Statut ton="warning" icone={TriangleAlert}>
          {comparaison}
        </Statut>
      ) : (
        <span className="text-texte-2">{comparaison}</span>
      )}
      {scheduled_slots > 0 ? (
        <span className="text-texte-2">
          {pluriel(scheduled_slots, "créneau", "créneaux")} à l&apos;emploi du
          temps.
        </span>
      ) : null}
    </div>
  );
}

export function SectionCharge({
  enseignant,
  nom,
}: {
  enseignant: string;
  nom: string;
}) {
  const { peut } = usePermissions();
  const { annee, lectureSeule } = useAnnee();
  const modifiable = peut("assignment.manage") && !lectureSeule;
  const lecture = useLecture<Charge>(
    annee ? `/staff/teachers/${enseignant}/workload` : null,
    { parametres: { year_id: annee?.id } },
  );
  const [retrait, setRetrait] = React.useState<Retrait | null>(null);
  const terminer = useEcriture<Retrait>({
    chemin: ({ genre, id }) => `/staff/assignments/${genre}/${id}/end`,
    corps: () => ({}),
    invalide: ["/staff", "/academics/classes"],
    succes: "Affectation terminée. L'historique est conservé.",
    apresSucces: () => setRetrait(null),
  });

  return (
    <SectionPage
      titre="Affectations et charge"
      aide={annee ? `Année ${annee.name}` : undefined}
      actions={
        modifiable ? (
          <Button asChild variant="secondary">
            <Link href="/personnel/affectations">Affecter des cours</Link>
          </Button>
        ) : null
      }
    >
      {!annee ? (
        <p className="text-small text-texte-2">
          Aucune année scolaire n&apos;est active : les affectations
          s&apos;afficheront dès son ouverture.
        </p>
      ) : (
        <EtatLecture
          lecture={lecture}
          titreErreur="La charge n'a pas pu être chargée."
          chargement={<SkeletonTable rows={3} columns={4} />}
        >
          {(charge) => (
            <div className="flex flex-col gap-4">
              <Bilan charge={charge} />
              {charge.alerts.length > 0 ? (
                <Alerte ton="attention" titre="À vérifier">
                  <ul className="flex list-disc flex-col gap-1 pl-5">
                    {charge.alerts.map((alerte, index) => (
                      <li key={index}>{alerte.message}</li>
                    ))}
                  </ul>
                </Alerte>
              ) : null}
              {charge.homerooms.length > 0 ? (
                <ul className="flex flex-col" aria-label="Classes titulaires">
                  {charge.homerooms.map((titulariat) => (
                    <li
                      key={titulariat.assignment_id}
                      className="flex min-h-11 items-center justify-between gap-3 border-b border-separateur text-small last:border-b-0"
                    >
                      <span>
                        Titulaire de{" "}
                        <span className="font-medium">
                          {titulariat.class.display_name}
                        </span>{" "}
                        <span className="text-texte-2">
                          depuis le {formatDate(titulariat.start_date)}
                        </span>
                      </span>
                      <MenuActions
                        libelle={`Actions pour la classe ${titulariat.class.display_name}`}
                        actions={[
                          modifiable && {
                            libelle: "Mettre fin au titulariat",
                            destructive: true,
                            surChoix: () =>
                              setRetrait({
                                genre: "homeroom",
                                id: titulariat.assignment_id,
                                libelle: `le titulariat de ${titulariat.class.display_name}`,
                              }),
                          },
                        ]}
                      />
                    </li>
                  ))}
                </ul>
              ) : null}
              {charge.courses.length > 0 ? (
                <Tableau
                  legende={`Cours confiés à ${nom}`}
                  lignes={charge.courses}
                  cle={(cours) => cours.assignment_id}
                  colonnes={[
                    {
                      cle: "subject",
                      titre: "Matière",
                      rendu: (cours) => <NomMatiere nom={cours.subject.name} />,
                    },
                    {
                      cle: "class",
                      titre: "Classe",
                      rendu: (cours) => (
                        <span className="max-md:pl-12">
                          {cours.class.display_name}
                        </span>
                      ),
                    },
                    {
                      cle: "start_date",
                      titre: "Depuis le",
                      secondaire: true,
                      mobile: "masquee",
                      rendu: (cours) =>
                        cours.status === "suspended" ? (
                          <Statut ton="warning" icone={CircleSlash}>
                            Suspendu
                          </Statut>
                        ) : (
                          formatDate(cours.start_date)
                        ),
                    },
                    {
                      cle: "weekly_hours",
                      titre: "Heures",
                      alignement: "droite",
                      mobile: "valeur",
                      rendu: (cours) => heures(cours.weekly_hours),
                    },
                  ]}
                  actions={
                    modifiable
                      ? (cours) => (
                          <MenuActions
                            libelle={`Actions pour ${cours.subject.name}, ${cours.class.display_name}`}
                            actions={[
                              {
                                libelle: "Retirer ce cours",
                                destructive: true,
                                surChoix: () =>
                                  setRetrait({
                                    genre: "courses",
                                    id: cours.assignment_id,
                                    libelle: `le cours ${cours.subject.name} en ${cours.class.display_name}`,
                                  }),
                              },
                            ]}
                          />
                        )
                      : undefined
                  }
                />
              ) : charge.homerooms.length === 0 ? (
                <p className="text-small text-texte-2">
                  Aucun cours ni aucune classe ne lui est confié cette année.
                </p>
              ) : null}
              {charge.hidden_courses > 0 ? (
                <p className="text-caption text-texte-2">
                  {pluriel(charge.hidden_courses, "autre cours", "autres cours")}{" "}
                  dans des classes que votre rôle ne couvre pas.
                </p>
              ) : null}
            </div>
          )}
        </EtatLecture>
      )}
      <ConfirmDialog
        open={retrait !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) {
            setRetrait(null);
            terminer.reset();
          }
        }}
        title={`Retirer ${retrait?.libelle ?? ""} ?`}
        description={
          <p>
            {nom} perd aujourd&apos;hui l&apos;accès aux élèves concernés.
            L&apos;affectation reste dans l&apos;historique.
          </p>
        }
        confirmLabel="Retirer"
        variant="destructive"
        loading={terminer.isPending}
        loadingLabel="Retrait…"
        error={terminer.error?.message}
        onConfirm={() => {
          if (retrait) terminer.mutate(retrait);
        }}
      />
    </SectionPage>
  );
}
