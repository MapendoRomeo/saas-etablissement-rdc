"use client";

/**
 * Deux listes que l'école tient elle-même : les catégories d'élèves, qui ciblent un
 * frais (FR-FIN-001), et les types de contrat du personnel (FR-TNT-009). Un élément
 * utilisé se désactive, il ne s'efface pas.
 */

import { z } from "zod";
import {
  ActionsFormulaire,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Referentiel } from "@/features/cash/configuration-caisse";
import type { TypeContrat } from "@/features/personnel/types";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useInvalider } from "@/lib/api/requetes";
import { usePermissions, useSession } from "@/lib/session";

const CATEGORIES = "/students/categories";
const TYPES = "/staff/contract-types";

type CategorieEleve = {
  id: string;
  name: string;
  active: boolean;
  version: number;
  /** Absent pour qui ne voit qu'une partie des élèves. */
  student_count?: number;
};

export function EcranListes() {
  const { peut, peutUn } = usePermissions();
  const categories = peut("student.read");
  const contrats = peutUn(["contract.read", "contract.create"]);
  // Un rôle composé peut tenir les frais sans lire les élèves : la page serait vide.
  if (!categories && !contrats) return <AccesRefuse />;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Catégories et contrats" />
      {categories ? <Categories /> : null}
      {contrats ? <TypesDeContrat /> : null}
    </CorpsPage>
  );
}

function Categories() {
  const { peut } = usePermissions();
  const { limited_permissions: limitees } = useSession();
  return (
    <Referentiel<CategorieEleve>
      titre="Catégories d'élèves"
      aide="Internes, boursiers, enfants du personnel… Chacune se choisit dans la fiche de l'élève, et un frais peut n'en viser qu'une."
      chemin={CATEGORIES}
      ajouter="Ajouter une catégorie"
      vide="Aucune catégorie : tous les élèves suivent les mêmes frais."
      // Commune à toute l'école : un rôle limité à une classe ne la change pas.
      modifiable={
        peut("fee.manage") ||
        (peut("student.update") && !limitees?.includes("student.update"))
      }
      etats={{ actif: "Proposée", inactif: "Désactivée" }}
      colonnes={[
        {
          cle: "student_count",
          titre: "Élèves",
          alignement: "droite",
          mobile: "precision",
          rendu: (categorie) => categorie.student_count ?? "—",
        },
      ]}
      formulaire={(categorie, surFin) => (
        <FormulaireCategorie categorie={categorie} surFin={surFin} />
      )}
    />
  );
}

const schemaCategorie = z.object({
  name: texteRequis("Indiquez le nom de la catégorie.", 80),
  active: z.boolean(),
});

function FormulaireCategorie({
  categorie,
  surFin,
}: {
  categorie: CategorieEleve | null;
  surFin: () => void;
}) {
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema: schemaCategorie,
    valeurs: { name: categorie?.name ?? "", active: categorie?.active ?? true },
  });
  const enregistrer = useEcriture<
    z.output<typeof schemaCategorie>,
    CategorieEleve
  >({
    methode: categorie ? "PUT" : "POST",
    chemin: categorie ? `${CATEGORIES}/${categorie.id}` : CATEGORIES,
    corps: (saisie) =>
      categorie ? { ...saisie, version: categorie.version } : saisie,
    invalide: [CATEGORIES, "/finance/fees"],
    succes: "Catégorie enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={() => {
          void invalider(CATEGORIES);
          surFin();
        }}
      />
      <ChampTexte
        nom="name"
        libelle="Nom"
        maxLength={80}
        aide="Par exemple : Internes, Boursiers, Enfants du personnel."
      />
      {categorie ? (
        <ChampInterrupteur
          nom="active"
          libelle="Proposée dans la fiche des élèves"
          aide="Désactivée, elle reste sur les élèves qui la portent déjà."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la catégorie"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function TypesDeContrat() {
  const { peut } = usePermissions();
  return (
    <Referentiel<TypeContrat>
      titre="Types de contrat"
      aide="Proposés quand vous rédigez le contrat d'un membre du personnel."
      chemin={TYPES}
      ajouter="Ajouter un type de contrat"
      vide="Aucun type de contrat : ajoutez ceux que votre école utilise, par exemple durée indéterminée, durée déterminée ou vacation."
      modifiable={peut("contract.create") && peut("contract.update")}
      etats={{ actif: "Proposé", inactif: "Désactivé" }}
      colonnes={[
        { cle: "code", titre: "Abréviation", rendu: (type) => type.code },
      ]}
      formulaire={(type, surFin) => (
        <FormulaireType type={type} surFin={surFin} />
      )}
    />
  );
}

const schemaType = z.object({
  name: texteRequis("Indiquez le nom du type de contrat.", 120),
  code: z
    .string()
    .trim()
    .toUpperCase()
    .regex(
      /^[\p{L}\p{N}._/-]{1,30}$/u,
      "De 1 à 30 lettres ou chiffres, sans espace, par exemple CDI.",
    ),
  active: z.boolean(),
});

function FormulaireType({
  type,
  surFin,
}: {
  type: TypeContrat | null;
  surFin: () => void;
}) {
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema: schemaType,
    valeurs: {
      name: type?.name ?? "",
      code: type?.code ?? "",
      active: type?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaType>, TypeContrat>({
    methode: type ? "PUT" : "POST",
    chemin: type ? `${TYPES}/${type.id}` : TYPES,
    corps: (saisie) =>
      type
        ? { ...saisie, description: type.description, version: type.version }
        : saisie,
    invalide: ["/staff"],
    succes: "Type de contrat enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={() => {
          void invalider(TYPES);
          surFin();
        }}
      />
      <ChampTexte
        nom="name"
        libelle="Nom"
        maxLength={120}
        aide="Par exemple : Contrat à durée indéterminée."
      />
      <ChampTexte
        nom="code"
        libelle="Abréviation"
        maxLength={30}
        aide="Courte et unique, par exemple CDI."
        className="md:max-w-60"
      />
      {type ? (
        <ChampInterrupteur
          nom="active"
          libelle="Proposé dans les nouveaux contrats"
          aide="Désactivé, il reste sur les contrats qui le portent déjà."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer le type de contrat"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
