"use client";

/**
 * Personnel (US-08-01) : employés, ou enseignants pour qui n'a que le droit de
 * les consulter (préfet, directeur des études). La vue choisie est dans l'URL.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { CalendarClock, TriangleAlert, UserPlus } from "lucide-react";
import { Avancement } from "@/components/patterns/avancement";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { AjoutEnseignant } from "@/features/personnel/ajout-enseignant";
import {
  ETATS_CONTRAT,
  STATUTS_EMPLOYE,
  StatutEmployeAffiche,
  TYPES_ENSEIGNANT,
  heures,
  joursAvant,
  pluriel,
} from "@/features/personnel/libelles";
import type { Enseignant, LigneEmploye } from "@/features/personnel/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { PARAMETRE_ANNEE, useAnnee, usePermissions } from "@/lib/session";

type Vue = "employes" | "enseignants";

/** Un contrat qui finit dans ce délai se prépare : il se voit dans la liste. */
const FIN_PROCHE = 60;

function ContratEnCours({ employe }: { employe: LigneEmploye }) {
  const { contract } = employe;
  if (!contract) {
    // Un employé parti n'a normalement plus de contrat.
    return employe.status === "active" || employe.status === "on_leave" ? (
      <Statut ton="warning" icone={TriangleAlert}>
        Sans contrat
      </Statut>
    ) : (
      <span className="text-texte-3">—</span>
    );
  }
  const { ton, icone, libelle } = ETATS_CONTRAT[contract.state];
  if (ton) {
    const date =
      contract.state === "upcoming" ? contract.start_date : contract.end_date;
    return (
      <Statut ton={ton} icone={icone}>
        {contract.contract_type}, {libelle.toLowerCase()}
        {date && contract.state !== "suspended"
          ? ` le ${formatDate(date)}`
          : ""}
      </Statut>
    );
  }
  const reste = contract.end_date ? joursAvant(contract.end_date) : null;
  if (reste !== null && reste <= FIN_PROCHE) {
    return (
      <Statut ton="warning" icone={CalendarClock}>
        {contract.contract_type} jusqu&apos;au {formatDate(contract.end_date!)}
        <span className="font-semibold text-alerte">
          {reste === 0 ? "aujourd'hui" : `${pluriel(reste, "jour")}`}
        </span>
      </Statut>
    );
  }
  return (
    <>
      {contract.contract_type}
      {contract.end_date ? (
        <span className="text-texte-2">
          {" "}
          jusqu&apos;au {formatDate(contract.end_date)}
        </span>
      ) : null}
    </>
  );
}

/** Une personne : sa pastille, son nom. */
function Personne({ nom }: { nom: string }) {
  return (
    <span className="flex items-center gap-3">
      <Initiales nom={nom} />
      <span className="min-w-0">{nom}</span>
    </span>
  );
}

function ListeEmployes({ ajouter }: { ajouter: React.ReactNode }) {
  const { peut } = usePermissions();
  const liste = useListe<LigneEmploye>("/staff/employees", {
    filtres: ["function", "status"],
  });
  const fonctions = useLecture<{ items: { name: string; count: number }[] }>(
    "/staff/functions",
  );
  return (
    <TableauListe
      liste={liste}
      legende="Employés de l'établissement"
      entite={{ singulier: "employé", pluriel: "employés" }}
      recherche="Nom ou numéro"
      filtres={[
        {
          cle: "function",
          libelle: "Fonction",
          options: (fonctions.data?.items ?? []).map(({ name, count }) => ({
            valeur: name,
            libelle: `${name} (${count})`,
          })),
        },
        {
          cle: "status",
          libelle: "Statut",
          options: Object.entries(STATUTS_EMPLOYE).map(
            ([valeur, { libelle }]) => ({ valeur, libelle }),
          ),
        },
      ]}
      cle={(employe) => employe.id}
      href={(employe) => `/personnel/${employe.id}`}
      vide={
        <EmptyState
          title="Aucun employé n'est encore enregistré."
          description="Enseignants, administration, entretien : chaque personne rémunérée a une fiche, avec ou sans compte de connexion."
          action={ajouter}
        />
      }
      colonnes={[
        {
          cle: "last_name",
          titre: "Nom",
          triable: true,
          rendu: (employe) => <Personne nom={employe.display_name} />,
        },
        {
          cle: "employee_number",
          titre: "Numéro",
          secondaire: true,
          mobile: "masquee",
          rendu: (employe) => (
            <span className="font-mono">{employe.employee_number}</span>
          ),
        },
        {
          cle: "function_title",
          titre: "Fonction",
          triable: true,
          rendu: (employe) => (
            <span className="max-md:pl-12">{employe.function_title}</span>
          ),
        },
        ...(peut("contract.read")
          ? [
              {
                cle: "contract",
                titre: "Contrat",
                mobile: "masquee" as const,
                rendu: (employe: LigneEmploye) => (
                  <ContratEnCours employe={employe} />
                ),
              },
            ]
          : []),
        {
          cle: "phone",
          titre: "Téléphone",
          secondaire: true,
          mobile: "masquee",
          rendu: (employe) =>
            employe.phone ?? <span className="text-texte-3">—</span>,
        },
        {
          cle: "status",
          titre: "Statut",
          mobile: "valeur",
          rendu: (employe) => <StatutEmployeAffiche statut={employe.status} />,
        },
      ]}
    />
  );
}

function ListeEnseignants({ ajouter }: { ajouter: React.ReactNode }) {
  const { peut } = usePermissions();
  const { annee } = useAnnee();
  const liste = useListe<Enseignant>("/staff/teachers", {
    filtres: ["status"],
    parametres: { year_id: annee?.id },
  });
  return (
    <TableauListe
      liste={liste}
      legende="Enseignants de l'établissement"
      entite={{ singulier: "enseignant", pluriel: "enseignants" }}
      recherche="Rechercher un enseignant"
      filtres={[
        {
          cle: "status",
          libelle: "Statut",
          options: [
            { valeur: "active", libelle: "Actif" },
            { valeur: "inactive", libelle: "Inactif" },
            { valeur: "archived", libelle: "Archivé" },
          ],
        },
      ]}
      cle={(enseignant) => enseignant.id}
      href={(enseignant) =>
        enseignant.employee && peut("employee.read")
          ? `/personnel/${enseignant.employee.id}`
          : `/personnel/enseignants/${enseignant.id}`
      }
      vide={
        <EmptyState
          title="Aucun enseignant n'est encore enregistré."
          description="Un enseignant est un employé, ou une personne bénévole."
          action={ajouter}
        />
      }
      colonnes={[
        {
          cle: "last_name",
          titre: "Nom",
          rendu: (enseignant) => <Personne nom={enseignant.display_name} />,
        },
        {
          cle: "teacher_type",
          titre: "Niveau",
          rendu: (enseignant) => (
            <span className="max-md:pl-12">
              {TYPES_ENSEIGNANT[enseignant.teacher_type]}
            </span>
          ),
        },
        {
          cle: "homeroom_count",
          titre: "Classes titulaires",
          alignement: "droite",
          secondaire: true,
          mobile: "masquee",
          rendu: (enseignant) => enseignant.homeroom_count,
        },
        {
          cle: "course_count",
          titre: "Cours",
          alignement: "droite",
          mobile: "masquee",
          rendu: (enseignant) => enseignant.course_count,
        },
        {
          cle: "hours",
          titre: "Heures confiées / contrat",
          alignement: "droite",
          mobile: "valeur",
          rendu: (enseignant) => {
            const { assigned_hours, contract_hours } = enseignant;
            const depasse =
              contract_hours !== null &&
              Number(assigned_hours) > Number(contract_hours);
            const texte = `${heures(assigned_hours)} / ${heures(contract_hours)}`;
            return (
              <span className="inline-flex items-center gap-3">
                {contract_hours !== null ? (
                  <Avancement
                    fait={Number(assigned_hours)}
                    total={Number(contract_hours)}
                    libelle={`${heures(assigned_hours)} confiées sur ${heures(contract_hours)}`}
                    className="hidden h-2 w-24 text-action lg:flex"
                  />
                ) : null}
                {depasse ? (
                  <Statut ton="warning" icone={TriangleAlert}>
                    {texte}
                  </Statut>
                ) : (
                  <span>{texte}</span>
                )}
              </span>
            );
          },
        },
        {
          cle: "status",
          titre: "Statut",
          mobile: "masquee",
          rendu: (enseignant) => (
            <Statut>
              {enseignant.status === "active"
                ? "Actif"
                : enseignant.status === "archived"
                  ? "Archivé"
                  : "Inactif"}
            </Statut>
          ),
        },
      ]}
    />
  );
}

export function EcranPersonnel() {
  const { peut } = usePermissions();
  const recherche = useSearchParams();
  const employes = peut("employee.read");
  const enseignants = peut("teacher.read");
  const vue: Vue =
    enseignants && (!employes || recherche.get("vue") === "enseignants")
      ? "enseignants"
      : "employes";
  const [ajout, setAjout] = React.useState(false);

  const ajouter =
    vue === "employes" ? (
      peut("employee.create") ? (
        <Button asChild>
          <Link href="/personnel/nouveau">
            <UserPlus aria-hidden="true" className="size-4.5" />
            Ajouter un employé
          </Link>
        </Button>
      ) : null
    ) : peut("teacher.manage") ? (
      <Button onClick={() => setAjout(true)}>
        <UserPlus aria-hidden="true" className="size-4.5" />
        Ajouter un enseignant
      </Button>
    ) : null;

  return (
    <CorpsPage>
      <EntetePage titre="Personnel" actions={ajouter}>
        {employes && enseignants ? (
          <ChoixSegmente
            libelle="Personnes affichées"
            className="self-start"
            segments={[
              { valeur: "employes", libelle: "Employés" },
              { valeur: "enseignants", libelle: "Enseignants" },
            ]}
            valeur={vue}
            // Repart d'une liste sans filtre : ils diffèrent d'une vue à l'autre.
            surChangement={(choix) =>
              remplacerParametres(
                { vue: choix === "enseignants" ? choix : null },
                { conserver: [PARAMETRE_ANNEE] },
              )
            }
          />
        ) : null}
      </EntetePage>
      {vue === "employes" ? (
        <ListeEmployes ajouter={ajouter} />
      ) : (
        <ListeEnseignants ajouter={ajouter} />
      )}
      <AjoutEnseignant ouvert={ajout} surFermeture={() => setAjout(false)} />
    </CorpsPage>
  );
}
