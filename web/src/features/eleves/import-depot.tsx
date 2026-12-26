"use client";

/**
 * Importer ses élèves : remplir le modèle, déposer le fichier. Le dépôt n'écrit
 * aucun élève ; il ouvre l'aperçu, où l'on corrige avant de confirmer.
 */

import * as React from "react";
import { useRouter } from "next/navigation";
import { CircleAlert, Download, Hourglass, Loader2, Undo2 } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import type { Colonne } from "@/components/patterns/tableau";
import { Televersement } from "@/components/patterns/televersement";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Button } from "@/components/ui/button";
import { BlocRepliable } from "@/features/eleves/champs-eleve";
import {
  useCategories,
  useClasses,
  usePeutImporter,
} from "@/features/eleves/donnees";
import { useFichier } from "@/features/eleves/import-fichier";
import type { Import, ResumeImport } from "@/features/eleves/import-types";
import { LIBELLES_RELATION, pluriel } from "@/features/eleves/libelles";
import type { Categorie, Classe } from "@/features/eleves/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { useAnnee } from "@/lib/session";

/** Ce qui tient, une fois encodé, dans une requête de l'API. */
const TAILLE_MAX = 750 * 1024;

/* Un tableur donne au CSV le type d'Excel ; sans tableur, Windows n'en donne
   aucun. Le serveur juge d'après le contenu. */
const TYPES = [
  "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  "text/csv",
  "application/vnd.ms-excel",
  "text/plain",
  "",
];

/** Contenu du fichier en base64 ; vide s'il est devenu illisible. */
function enBase64(fichier: File): Promise<string> {
  return new Promise((resoudre) => {
    const lecteur = new FileReader();
    lecteur.onloadend = () =>
      resoudre(String(lecteur.result ?? "").split(",")[1] ?? "");
    lecteur.readAsDataURL(fichier);
  });
}

const COLONNES: readonly Colonne<Import>[] = [
  { cle: "file_name", titre: "Fichier", rendu: (i) => i.file_name },
  {
    cle: "created_at",
    titre: "Déposé le",
    className: "tabular",
    rendu: (i) => formatDate(i.created_at),
  },
  {
    cle: "created_by",
    titre: "Par",
    mobile: "precision",
    rendu: (i) => i.created_by.label ?? "",
  },
  { cle: "status", titre: "Résultat", rendu: (i) => <Resultat import={i} /> },
];

function Resultat({ import: depose }: { import: Import }) {
  const { status, imported_count, pending_count } = depose;
  const importes = pluriel(imported_count, "élève importé", "élèves importés");
  if (status === "cancelled") {
    return (
      <Statut ton="neutral" icone={Undo2}>
        Annulé
      </Statut>
    );
  }
  if (status === "draft") {
    return (
      <Statut ton="info" icone={Hourglass}>
        À relire, {pluriel(pending_count, "ligne", "lignes")}
      </Statut>
    );
  }
  return pending_count > 0 ? (
    <Statut ton="warning" icone={CircleAlert}>
      {importes}, {pending_count} à régler
    </Statut>
  ) : (
    <Statut>{importes}</Statut>
  );
}

/**
 * Les mêmes que dans le modèle Excel ; un CSV n'a pas de seconde feuille où les
 * écrire. Une liste vide peut aussi n'être pas lisible par ce compte : l'aide dit
 * alors quoi écrire, sans prétendre que l'école n'en a aucune.
 */
function valeursAdmises(
  classes: readonly Classe[],
  categories: readonly Categorie[],
) {
  const noms = (liste: readonly string[], sinon: string) =>
    liste.length > 0 ? liste.join(", ") : sinon;
  return [
    {
      libelle: "Colonnes obligatoires",
      valeur:
        "Nom, Prénom, Sexe, Date de naissance, et pour le premier tuteur son nom, son prénom, son lien et son téléphone ou son e-mail",
    },
    { libelle: "Sexe", valeur: "M ou F, garçon ou fille" },
    {
      libelle: "Date de naissance",
      valeur: "14/03/2012, 14-3-2012 ou 14 mars 2012",
    },
    {
      libelle: "Classe",
      valeur: noms(
        classes.map(({ display_name }) => display_name),
        "Le nom de la classe dans l'école",
      ),
    },
    {
      libelle: "Catégorie",
      valeur: noms(
        categories.map(({ name }) => name),
        "Facultative : une catégorie de l'école",
      ),
    },
    {
      libelle: "Lien du tuteur",
      valeur: Object.values(LIBELLES_RELATION).join(", "),
    },
    { libelle: "Téléphone", valeur: "0812 345 678 ou +243 812 345 678" },
  ];
}

export function ImporterDesEleves() {
  return usePeutImporter() ? <Depot /> : <AccesRefuse />;
}

function Depot() {
  const router = useRouter();
  const { annee, lectureSeule } = useAnnee();
  const { classes, lecture: lectureClasses } = useClasses();
  const ouvertes = classes.filter(({ status }) => status === "active");
  const categories = useCategories();
  const modele = useFichier("/students/imports/template", "modele-eleves");
  const precedents = useListe<Import>("/students/imports");
  const [nom, setNom] = React.useState("");
  const deposer = useEcriture<Record<string, unknown>, ResumeImport>({
    chemin: "/students/imports",
    invalide: ["/students/imports"],
    apresSucces: ({ id }) => router.push(`/eleves/import/${id}`),
  });
  const occupe = deposer.isPending || deposer.isSuccess;

  async function recevoir([fichier]: File[]) {
    if (!fichier) return;
    setNom(fichier.name);
    deposer.mutate({
      file_name: fichier.name,
      content_base64: await enBase64(fichier),
      year_id: annee?.id,
    });
  }

  return (
    <CorpsPage>
      <EntetePage titre="Importer des élèves" precision={annee?.name} />
      {lectureSeule ? (
        <Alerte titre="L'année affichée est clôturée.">
          Choisissez une année ouverte pour y importer des élèves.
        </Alerte>
      ) : (
        <>
          {lectureClasses.isSuccess && ouvertes.length === 0 ? (
            <Alerte
              ton="attention"
              titre={`Aucune classe n'est ouverte${annee ? ` en ${annee.name}` : ""}.`}
            >
              Créez d&apos;abord vos classes : chaque élève entre dans la sienne.
            </Alerte>
          ) : null}
          <SectionPage
            titre="1. Remplir le modèle"
            aide="Une ligne par élève, avec sa classe et ses tuteurs. Votre propre liste convient aussi, si ses colonnes portent les mêmes titres."
          >
            <div className="flex flex-wrap items-center gap-2">
              <Button
                variant="secondary"
                loading={modele.enCours}
                loadingText="Préparation…"
                onClick={() =>
                  void modele.charger("xlsx", { year_id: annee?.id })
                }
              >
                <Download aria-hidden="true" className="size-4.5" />
                Télécharger le modèle Excel
              </Button>
              <Button
                variant="ghost"
                disabled={modele.enCours}
                onClick={() => void modele.charger("csv", { year_id: annee?.id })}
              >
                Modèle CSV
              </Button>
            </div>
            {modele.echec ? <AlerteErreur titre={modele.echec.message} /> : null}
            <BlocRepliable titre="Ce que chaque colonne accepte">
              <ListeDefinitions elements={valeursAdmises(ouvertes, categories)} />
            </BlocRepliable>
          </SectionPage>
          <SectionPage
            titre="2. Déposer le fichier"
            aide="Rien n'est enregistré à cette étape : vous relisez et corrigez avant de confirmer."
          >
            <Televersement
              libelle="Choisir le fichier"
              types={TYPES}
              formats="Excel ou CSV, 2 000 élèves"
              tailleMax={TAILLE_MAX}
              fichiers={[]}
              desactive={occupe}
              surDepot={(fichiers) => void recevoir(fichiers)}
            />
            {occupe ? (
              <p
                role="status"
                className="flex items-center gap-2 text-small text-texte-2"
              >
                <Loader2 aria-hidden="true" className="size-4.5 animate-spin" />
                Lecture de {nom}…
              </p>
            ) : null}
            {deposer.error ? (
              <AlerteErreur
                titre={deposer.error.message}
                requestId={
                  deposer.error.statut >= 500
                    ? deposer.error.requestId
                    : undefined
                }
              />
            ) : null}
          </SectionPage>
        </>
      )}
      {precedents.lecture.data?.total || precedents.lecture.error ? (
        <SectionPage titre="Imports précédents">
          <TableauListe
            liste={precedents}
            legende="Imports précédents"
            entite={{ singulier: "import", pluriel: "imports" }}
            colonnes={COLONNES}
            cle={({ id }) => id}
            href={({ id }) => `/eleves/import/${id}`}
          />
        </SectionPage>
      ) : null}
    </CorpsPage>
  );
}
