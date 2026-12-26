"use client";

import Link from "next/link";
import { Archive, CircleAlert, Clock, CopyCheck, FileUp, LogOut } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import type { Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { useClasses, usePeutImporter } from "@/features/eleves/donnees";
import {
  LIBELLES_GENRE,
  LIBELLES_STATUT_ELEVE,
  enOptions,
  inscritsDans,
} from "@/features/eleves/libelles";
import { LIGNES_DE_PERSONNES, Personne } from "@/features/eleves/personne";
import type { LigneEleve, StatutEleve } from "@/features/eleves/types";
import { formatDate } from "@/lib/format";
import { SiPermission, useAnnee, usePermissions } from "@/lib/session";

export function StatutDeLEleve({ statut }: { statut: StatutEleve }) {
  const libelle = LIBELLES_STATUT_ELEVE[statut];
  // Au téléphone, l'état normal se tait : la place va au nom et à la classe.
  if (statut === "active") {
    return <Statut className="max-md:sr-only">{libelle}</Statut>;
  }
  return (
    <Statut ton="neutral" icone={statut === "archived" ? Archive : LogOut}>
      {libelle}
    </Statut>
  );
}

const COLONNES: readonly Colonne<LigneEleve>[] = [
  {
    cle: "display_name",
    titre: "Nom",
    triable: true,
    rendu: (e) => <Personne nom={e.display_name} eleve={e} />,
  },
  {
    cle: "class",
    titre: "Classe",
    triable: true,
    rendu: (e) =>
      e.class?.display_name ??
      (e.draft_enrollment ? (
        <Statut ton="info" icone={Clock}>
          Préinscrit, {e.draft_enrollment.class.display_name}
        </Statut>
      ) : // Attendu pour un élève parti ; à régler pour un élève présent.
      e.status === "active" ? (
        <Statut ton="warning" icone={CircleAlert}>
          Sans classe
        </Statut>
      ) : (
        <span className="text-texte-3">Sans classe</span>
      )),
  },
  {
    cle: "matricule",
    titre: "Matricule",
    triable: true,
    mobile: "masquee",
    className: "whitespace-nowrap tabular",
    rendu: (e) => <span className="text-texte-2">{e.matricule}</span>,
  },
  {
    cle: "gender",
    titre: "Sexe",
    mobile: "masquee",
    secondaire: true,
    rendu: (e) => (e.gender ? LIBELLES_GENRE[e.gender] : ""),
  },
  {
    cle: "birth_date",
    titre: "Naissance",
    triable: true,
    mobile: "masquee",
    secondaire: true,
    className: "tabular",
    rendu: (e) => (e.birth_date ? formatDate(e.birth_date) : ""),
  },
  {
    cle: "status",
    titre: "Statut",
    triable: true,
    mobile: "valeur",
    rendu: (e) => <StatutDeLEleve statut={e.status} />,
  },
];

export function ListeEleves() {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const { classes } = useClasses();
  // Les inscrits de l'année, à ne pas confondre avec tous les élèves de la liste.
  const inscrits = inscritsDans(classes);
  const liste = useListe<LigneEleve>("/students", {
    filtres: ["class_id", "status", "enrolled"],
    parametres: { year_id: annee?.id },
  });
  const inscrire = (
    <SiPermission code="student.create">
      <Button asChild>
        <Link href="/eleves/nouveau">Inscrire un élève</Link>
      </Button>
    </SiPermission>
  );
  const peutImporter = usePeutImporter();
  return (
    <CorpsPage>
      <EntetePage
        titre="Élèves"
        precision={inscrits && annee ? `${inscrits} en ${annee.name}` : inscrits}
        actions={
          <>
            {inscrire}
            <MenuActions
              contour
              libelle="Autres actions sur les élèves"
              actions={[
                peutImporter && {
                  libelle: "Importer un fichier",
                  icone: FileUp,
                  href: "/eleves/import",
                },
                peut("student.update") && {
                  libelle: "Doublons possibles",
                  icone: CopyCheck,
                  href: "/eleves/doublons",
                },
              ]}
            />
          </>
        }
      />
      <TableauListe
        liste={liste}
        legende="Élèves de l'établissement"
        entite={{ singulier: "élève", pluriel: "élèves" }}
        recherche="Nom ou matricule"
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
            options: enOptions(LIBELLES_STATUT_ELEVE),
          },
          {
            cle: "enrolled",
            libelle: "Inscription",
            options: [
              { valeur: "true", libelle: "Avec une classe" },
              { valeur: "draft", libelle: "Préinscrits" },
              { valeur: "false", libelle: "Sans classe" },
            ],
          },
        ]}
        className={LIGNES_DE_PERSONNES}
        cle={(eleve) => eleve.id}
        href={(eleve) => `/eleves/${eleve.id}`}
        colonnes={COLONNES}
        vide={
          <EmptyState
            title="Aucun élève n'est encore enregistré."
            description="Inscrivez un premier élève avec ses tuteurs et sa classe."
            action={
              <div className="flex flex-wrap justify-center gap-2">
                {inscrire}
                {/* Une école qui arrive a déjà sa liste quelque part. */}
                {peutImporter ? (
                  <Button asChild variant="secondary">
                    <Link href="/eleves/import">Importer un fichier</Link>
                  </Button>
                ) : null}
              </div>
            }
          />
        }
      />
    </CorpsPage>
  );
}
