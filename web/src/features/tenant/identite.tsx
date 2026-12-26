"use client";

import { useRouter } from "next/navigation";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  Formulaire,
  choixRequis,
  emailOptionnel,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { SectionImages } from "@/features/tenant/images-ecole";
import { MONNAIES } from "@/features/tenant/libelles";
import type { Ecole } from "@/features/tenant/types";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const RETOUR = "/configuration/etablissement";

const schemaIdentite = z.object({
  name: texteRequis("Indiquez le nom de l'école."),
  legal_name: texteOptionnel(200),
  motto: texteOptionnel(200),
  school_code: texteOptionnel(40),
  approval_number: texteOptionnel(80),
  education_province: texteOptionnel(120),
  district: texteOptionnel(120),
  commune: texteOptionnel(120),
  address: texteOptionnel(300),
  phone: texteOptionnel(40),
  email: emailOptionnel(),
  base_currency: choixRequis("Choisissez la monnaie de référence."),
});

export function EcranIdentite() {
  const { peut } = usePermissions();
  // La fiche se consulte avec `tenant.settings.read` ; ce formulaire, non.
  return peut("tenant.settings.update") ? <PageIdentite /> : <AccesRefuse />;
}

function PageIdentite() {
  const lecture = useLecture<Ecole>("/school");
  const nouvelle = lecture.data?.id === null;
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre="Identité de l'établissement"
        contexte={
          nouvelle
            ? "Le logo et la signature s'ajouteront une fois l'identité enregistrée."
            : undefined
        }
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="L'identité n'a pas pu être chargée."
        chargement={
          <SkeletonTable rows={8} columns={1} label="Chargement de l'identité…" />
        }
      >
        {(ecole) => (
          <>
            {ecole.id ? <SectionImages ecole={ecole} /> : null}
            <FormulaireIdentite
              key={ecole.version}
              ecole={ecole}
              surRechargement={() => void lecture.refetch()}
            />
          </>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}

function FormulaireIdentite({
  ecole,
  surRechargement,
}: {
  ecole: Ecole;
  surRechargement: () => void;
}) {
  const router = useRouter();
  const formulaire = useFormulaire({
    schema: schemaIdentite,
    valeurs: {
      name: ecole.name,
      legal_name: ecole.legal_name ?? "",
      motto: ecole.motto ?? "",
      school_code: ecole.school_code ?? "",
      approval_number: ecole.approval_number ?? "",
      education_province: ecole.education_province ?? "",
      district: ecole.district ?? "",
      commune: ecole.commune ?? "",
      address: ecole.address ?? "",
      phone: ecole.phone ?? "",
      email: ecole.email ?? "",
      base_currency: ecole.base_currency,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaIdentite>, Ecole>({
    methode: "PUT",
    chemin: "/school",
    corps: (saisie) => ({ ...saisie, version: ecole.version }),
    // La monnaie et le nom de l'école sont aussi lus dans la session.
    invalide: ["/school", "/me"],
    succes: "Identité enregistrée.",
    apresSucces: () => router.push(RETOUR),
  });
  useAvertissementSortie(
    formulaire.formState.isDirty && !enregistrer.isSuccess,
  );
  return (
    <>
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={surRechargement}
      />
      <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
        <SectionPage titre="Nom" className="gap-4">
          <ChampTexte nom="name" libelle="Nom de l'école" maxLength={200} />
          <ChampTexte
            nom="legal_name"
            libelle="Dénomination officielle"
            aide="Si elle diffère du nom d'usage, par exemple celle de l'arrêté d'agrément."
            facultatif
          />
          <ChampTexte
            nom="motto"
            libelle="Devise de l'école"
            aide="Par exemple « Savoir et servir »."
            facultatif
          />
        </SectionPage>
        <SectionPage titre="Références officielles" className="gap-4">
          <ChampTexte
            nom="school_code"
            libelle="Code de l'école"
            className="md:max-w-60"
            facultatif
          />
          <ChampTexte
            nom="approval_number"
            libelle="Numéro d'agrément"
            className="md:max-w-90"
            facultatif
          />
          <ChampTexte
            nom="education_province"
            libelle="Province éducationnelle"
            aide="Par exemple Kinshasa-Lukunga."
            facultatif
          />
          <ChampTexte nom="district" libelle="Sous-division" facultatif />
        </SectionPage>
        <SectionPage titre="Coordonnées" className="gap-4">
          <ChampTexte nom="commune" libelle="Commune" facultatif />
          <ChampTexte nom="address" libelle="Adresse" facultatif />
          <ChampTexte
            nom="phone"
            libelle="Téléphone"
            type="tel"
            inputMode="tel"
            className="md:max-w-60"
            facultatif
          />
          <ChampTexte
            nom="email"
            libelle="E-mail"
            type="email"
            inputMode="email"
            facultatif
          />
        </SectionPage>
        <SectionPage titre="Monnaie" className="gap-4">
          <ChampChoix
            nom="base_currency"
            libelle="Monnaie de référence"
            className="md:max-w-90"
            desactive={!ecole.base_currency_editable}
            aide={
              ecole.base_currency_editable
                ? "Sert aux totaux et aux rapports. Elle ne change plus après la première opération financière."
                : "Fixée : des opérations financières sont déjà enregistrées dans cette monnaie."
            }
            options={Object.entries(MONNAIES).map(([valeur, libelle]) => ({
              valeur,
              libelle,
            }))}
          />
        </SectionPage>
        <BarreActions>
          <ActionsFormulaire
            libelle="Enregistrer l'identité"
            surAnnulation={() => router.push(RETOUR)}
          />
        </BarreActions>
      </Formulaire>
    </>
  );
}
