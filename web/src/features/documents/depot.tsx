"use client";

import * as React from "react";
import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampChoix,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  Televersement,
  envoyerFichier,
  type FichierDepose,
} from "@/components/patterns/televersement";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { appelApi } from "@/lib/api/client";
import { ErreurApi, useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions, useSession } from "@/lib/session";
import { MentionReserve } from "./mention-reserve";
import {
  LIBELLES_ENTITES,
  type DepotOuvert,
  type DocumentRecu,
  type NiveauAcces,
  type ReglagesDocuments,
  type SaisieDocument,
  type TypeEntite,
} from "./types";

/** Entité à laquelle le document sera rattaché. */
export type EntiteLiee = { type: TypeEntite; id: string | null; libelle?: string };

async function exiger<T>(
  methode: "POST" | "DELETE",
  chemin: string,
  corps?: unknown,
): Promise<T> {
  const reponse = await appelApi<T>(methode, chemin, { corps });
  if (!reponse.ok) throw new ErreurApi(reponse);
  return reponse.donnees;
}

const INTERROMPU = new ErreurApi({
  statut: 0,
  code: "UPLOAD_INTERRUPTED",
  message:
    "L'envoi du fichier a été interrompu. Vérifiez votre connexion, puis renvoyez le document.",
  details: [],
});

/**
 * Réserve une URL, envoie le fichier au stockage puis fait vérifier ce qui est
 * réellement arrivé. Un envoi manqué ne laisse pas de document fantôme.
 */
export async function deposer(
  saisie: SaisieDocument,
  fichier: File,
  options: {
    surProgression: (part: number) => void;
    signal: AbortSignal;
  },
): Promise<DocumentRecu> {
  const { document: ouvert, upload } = await exiger<DepotOuvert>(
    "POST",
    "/documents",
    saisie,
  );
  const envoye = await envoyerFichier(upload.url, fichier, {
    ...options,
    entetes: upload.headers,
  });
  if (!envoye) {
    // Au pire, le serveur oublie de lui-même un dépôt jamais finalisé.
    void appelApi("DELETE", `/documents/${ouvert.id}`);
    throw INTERROMPU;
  }
  return exiger<DocumentRecu>("POST", `/documents/${ouvert.id}/complete`);
}

/** Feuille de dépôt ; `entite` fixe l'élément lié, sinon on le choisit. */
export function FeuilleDepot({
  ouverte,
  surOuverture,
  entite,
}: {
  ouverte: boolean;
  surOuverture: (ouverte: boolean) => void;
  entite?: EntiteLiee;
}) {
  return (
    <Sheet open={ouverte} onOpenChange={surOuverture}>
      <SheetContent
        titre="Ajouter un document"
        description={
          entite
            ? [LIBELLES_ENTITES[entite.type], entite.libelle]
                .filter(Boolean)
                .join(" · ")
            : undefined
        }
      >
        <DepotAvecReglages entite={entite} surFin={() => surOuverture(false)} />
      </SheetContent>
    </Sheet>
  );
}

function DepotAvecReglages(props: { entite?: EntiteLiee; surFin: () => void }) {
  const reglages = useLecture<ReglagesDocuments>("/documents/settings");
  return (
    <EtatLecture
      lecture={reglages}
      titreErreur="Le dépôt de documents n'est pas accessible."
    >
      {(donnees) =>
        donnees.storage_available ? (
          <FormulaireDepot reglages={donnees} {...props} />
        ) : (
          <Alerte ton="attention" titre="Le dépôt n'est pas disponible.">
            Le stockage des documents n&apos;est pas configuré sur cette
            plateforme. Contactez votre administrateur.
          </Alerte>
        )
      }
    </EtatLecture>
  );
}

const schema = z
  .object({
    owner_type: choixRequis("Choisissez à quoi se rattache le document."),
    owner_id: z.string(),
    original_filename: z.custom<File | null>(
      (valeur) => valeur instanceof File,
      "Choisissez un fichier.",
    ),
    category: choixRequis("Choisissez une catégorie."),
    title: texteOptionnel(160),
    access_level: z.string(),
  })
  .refine((saisie) => saisie.owner_type === "school" || saisie.owner_id, {
    path: ["owner_id"],
    message: "Choisissez l'élément concerné.",
  });

/** Entités proposées sur la page générale, avec la permission de les lire. */
const ENTITES_CHOIX: { type: TypeEntite; permission: string | null }[] = [
  { type: "school", permission: null },
  { type: "student", permission: "student.read" },
  { type: "class", permission: "academic.class.read" },
  { type: "employee", permission: "employee.read" },
];

function FormulaireDepot({
  reglages,
  entite,
  surFin,
}: {
  reglages: ReglagesDocuments;
  entite?: EntiteLiee;
  surFin: () => void;
}) {
  const { peut } = usePermissions();
  // Un rôle limité à des classes ne dépose pas pour toute l'école.
  const limite = useSession().limited_permissions?.includes("document.upload");
  const invalider = useInvalider();
  const [envoi, setEnvoi] = React.useState<number | null>(null);
  const controleur = React.useRef<AbortController | null>(null);
  // Fermer la feuille pendant l'envoi l'interrompt.
  React.useEffect(() => () => controleur.current?.abort(), []);

  const formulaire = useFormulaire({
    schema,
    valeurs: {
      owner_type: entite?.type ?? "",
      owner_id: entite?.id ?? "",
      original_filename: null,
      // Depuis un contrat, on dépose le contrat signé.
      category: entite?.type === "contract" ? "contract" : "",
      title: "",
      access_level: "",
    },
  });
  const [type, categorie] = formulaire.watch(["owner_type", "category"]);
  // Changer de rattachement efface ce qui dépendait du précédent : un élève resté
  // choisi, ou un partage avec sa famille, ferait refuser l'envoi sans dire pourquoi.
  const { setValue } = formulaire;
  const rattachement = React.useRef(type);
  React.useEffect(() => {
    if (rattachement.current === type) return;
    rattachement.current = type;
    setValue("owner_id", "");
    setValue("category", "");
    setValue("access_level", "");
  }, [type, setValue]);
  const categories = reglages.categories.filter(
    ({ owner_types: types }) =>
      types.length === 0 || types.includes(type as TypeEntite),
  );
  // Ce qui montre un salaire se lit avec le droit de voir les salaires.
  const salaire =
    type === "contract" ||
    categorie === "contract" ||
    categorie === "payroll_proof";
  // Identité, santé, contrats et salaires sont toujours réservés : l'API l'impose.
  const reserve =
    type === "contract" ||
    categories.some(({ code, sensitive }) => code === categorie && sensitive);

  async function envoyer(saisie: z.output<typeof schema>) {
    const fichier = saisie.original_filename;
    if (!fichier) return;
    controleur.current = new AbortController();
    const { signal } = controleur.current;
    setEnvoi(0);
    try {
      const recu = await deposer(
        {
          owner_type: saisie.owner_type as TypeEntite,
          owner_id: saisie.owner_type === "school" ? null : saisie.owner_id,
          category: saisie.category,
          title: saisie.title,
          original_filename: fichier.name,
          mime_type: fichier.type,
          size_bytes: fichier.size,
          access_level: reserve
            ? "restricted"
            : ((saisie.access_level || "staff") as NiveauAcces),
        },
        fichier,
        { surProgression: setEnvoi, signal },
      );
      toast.success(
        recu.scan.state === "unavailable"
          ? "Document reçu. Il reste bloqué tant qu'aucun antivirus n'est configuré."
          : "Document reçu. Il sera disponible après l'analyse antivirus.",
      );
      surFin();
    } finally {
      setEnvoi(null);
      void invalider("/documents");
    }
  }

  return (
    <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
      {reglages.scanner_available ? null : (
        <Alerte
          ton="attention"
          titre="Aucun antivirus n'est configuré pour l'instant."
        >
          Le document sera conservé, mais personne ne pourra le télécharger
          avant son analyse.
        </Alerte>
      )}
      {entite ? null : (
        <>
          <ChampChoix
            nom="owner_type"
            libelle="Rattacher à"
            options={ENTITES_CHOIX.filter(({ permission }) =>
              permission === null ? !limite : peut(permission),
            ).map(({ type: valeur }) => ({
              valeur,
              libelle: LIBELLES_ENTITES[valeur],
            }))}
          />
          <ChoixEntite key={type} type={type as TypeEntite} />
        </>
      )}
      <Champ nom="original_filename" libelle="Fichier">
        {({ value, onChange, disabled }) => {
          const fichier = value as unknown as File | "";
          const fichiers: FichierDepose[] = fichier
            ? [
                {
                  id: "fichier",
                  nom: fichier.name,
                  taille: fichier.size,
                  etat: envoi === null ? "pret" : "envoi",
                  progression: envoi ?? undefined,
                },
              ]
            : [];
          return (
            <Televersement
              libelle="Choisir un fichier"
              types={reglages.mime_types.map(({ code }) => code)}
              formats={reglages.mime_types.map(({ label }) => label).join(", ")}
              tailleMax={reglages.max_size_bytes}
              fichiers={fichiers}
              desactive={disabled || envoi !== null}
              surDepot={([premier]) => onChange(premier ?? null)}
              surRetrait={envoi === null ? () => onChange(null) : undefined}
            />
          );
        }}
      </Champ>
      <ChampChoix
        nom="category"
        libelle="Catégorie"
        desactive={!type}
        options={categories.map(({ code, label }) => ({
          valeur: code,
          libelle: label,
        }))}
      />
      <ChampTexte
        nom="title"
        libelle="Titre"
        facultatif
        maxLength={160}
        aide="Sans titre, le nom du fichier est repris."
      />
      {reserve ? (
        <p className="flex flex-wrap items-center gap-x-2 text-small text-texte-2">
          <MentionReserve
            document={{ access_level: "restricted", sensitive: true }}
          />
          {salaire
            ? "Seules les personnes qui voient les salaires pourront le lire."
            : "Seules les personnes habilitées pourront le lire."}
        </p>
      ) : (
        <ChampChoix
          nom="access_level"
          libelle="Qui peut le lire"
          facultatif
          invite="L'équipe"
          options={[
            { valeur: "staff", libelle: "L'équipe" },
            ...(type === "student"
              ? [{ valeur: "family", libelle: "L'équipe et la famille" }]
              : type === "class"
                ? [
                    {
                      valeur: "family",
                      libelle: "L'équipe et les familles de la classe",
                    },
                  ]
                : []),
            { valeur: "restricted", libelle: "Réservé" },
          ]}
        />
      )}
      <ActionsFormulaire
        libelle="Envoyer le document"
        libelleEnCours={
          envoi === null || envoi >= 1
            ? "Vérification…"
            : `Envoi… ${Math.round(envoi * 100)} %`
        }
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

type EleveRef = { id: string; display_name: string; matricule: string };
type ClasseRef = { id: string; display_name: string };
type EmployeRef = {
  id: string;
  display_name: string;
  employee_number: string;
};

function ChoixEntite({ type }: { type: TypeEntite | "" }) {
  const commun = { nom: "owner_id", libelle: "Élément concerné" } as const;
  switch (type) {
    case "student":
      return (
        <ChampRecherche<EleveRef>
          {...commun}
          libelle="Élève"
          chemin="/students"
          cleDe={(eleve) => eleve.id}
          libelleDe={(eleve) => eleve.display_name}
          detailDe={(eleve) => eleve.matricule}
        />
      );
    case "class":
      return (
        <ChampRecherche<ClasseRef>
          {...commun}
          libelle="Classe"
          chemin="/academics/classes"
          cleDe={(classe) => classe.id}
          libelleDe={(classe) => classe.display_name}
        />
      );
    case "employee":
      return (
        <ChampRecherche<EmployeRef>
          {...commun}
          libelle="Membre du personnel"
          chemin="/staff/employees"
          cleDe={(employe) => employe.id}
          libelleDe={(employe) => employe.display_name}
          detailDe={(employe) => employe.employee_number}
        />
      );
    default:
      return null;
  }
}
