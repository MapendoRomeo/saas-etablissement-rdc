"use client";

/**
 * Nouvel employé (US-08-01, UC-HR-001) : identité et fonction, puis au choix
 * profil enseignant, contrat et compte, enregistrés ensemble ou pas du tout.
 */

import * as React from "react";
import { useRouter } from "next/navigation";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampCase,
  ChampDate,
  ChampInterrupteur,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  dateOptionnelle,
  dateRequise,
  emailOptionnel,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Input } from "@/components/ui/input";
import {
  ChampsContrat,
  SALAIRE_INVALIDE,
  enDevise,
  heuresOptionnelles,
  lireSalaire,
} from "@/features/personnel/champs-contrat";
import {
  useCreationSansDoublon,
  type ChoixIdentite,
} from "@/features/personnel/homonymes";
import { SEGMENTS_TYPE_ENSEIGNANT } from "@/features/personnel/libelles";
import type { Compte, Employe } from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import { useSession, usePermissions } from "@/lib/session";

const schema = z
  .object({
    last_name: texteRequis("Indiquez le nom.", 100),
    middle_name: texteOptionnel(100),
    first_name: texteRequis("Indiquez le prénom.", 100),
    gender: z.string().transform((valeur) => valeur || null),
    birth_date: dateOptionnelle(),
    phone: texteOptionnel(30),
    email: emailOptionnel(),
    address: texteOptionnel(300),
    function_title: texteRequis("Indiquez la fonction.", 120),
    hire_date: dateRequise("Indiquez la date d'embauche."),
    employee_number: texteOptionnel(30),
    user_id: z.string().transform((valeur) => valeur || null),
    enseigne: z.boolean(),
    teacher_type: z.string(),
    qualifications: texteOptionnel(1000),
    avec_contrat: z.boolean(),
    contract_type_id: z.string(),
    start_date: z.string(),
    end_date: dateOptionnelle(),
    weekly_hours: heuresOptionnelles,
    base_salary: z.string(),
    currency: z.string(),
    activate: z.boolean(),
  })
  .superRefine((saisie, contexte) => {
    const refuser = (champ: string, message: string) =>
      contexte.addIssue({ code: "custom", path: [champ], message });
    if (saisie.enseigne && !saisie.teacher_type) {
      refuser("teacher_type", "Choisissez le niveau enseigné.");
    }
    if (!saisie.avec_contrat) return;
    if (!saisie.contract_type_id) {
      refuser("contract_type_id", "Choisissez le type de contrat.");
    }
    if (!saisie.start_date) {
      refuser("start_date", "Indiquez la date de début.");
    } else if (saisie.start_date < saisie.hire_date) {
      refuser("start_date", "Le contrat commence à l'embauche au plus tôt.");
    } else if (saisie.end_date && saisie.end_date < saisie.start_date) {
      refuser("end_date", "La fin suit le début du contrat.");
    }
    if (lireSalaire(saisie.base_salary, saisie.currency) === null) {
      refuser("base_salary", SALAIRE_INVALIDE[enDevise(saisie.currency)]);
    }
  });

type Saisie = z.output<typeof schema>;

/** Corps attendu par `POST /staff/employees`. */
function enCorps(saisie: Saisie & ChoixIdentite) {
  const {
    enseigne,
    teacher_type,
    qualifications,
    avec_contrat,
    contract_type_id,
    start_date,
    end_date,
    weekly_hours,
    base_salary,
    currency,
    activate,
    ...employe
  } = saisie;
  return {
    ...employe,
    teacher: enseigne ? { teacher_type, qualifications } : undefined,
    contract: avec_contrat
      ? {
          contract_type_id,
          start_date,
          end_date,
          weekly_hours,
          base_salary_minor: lireSalaire(base_salary, currency),
          currency,
          activate,
        }
      : undefined,
  };
}

/** Champ de l'API → champ de l'écran, pour y placer les refus. */
const CORRESPONDANCES = {
  "teacher.teacher_type": "teacher_type",
  "teacher.qualifications": "qualifications",
  "contract.contract_type_id": "contract_type_id",
  "contract.start_date": "start_date",
  "contract.end_date": "end_date",
  "contract.weekly_hours": "weekly_hours",
  "contract.base_salary_minor": "base_salary",
  "contract.currency": "currency",
};

/** Fonction libre, avec celles déjà utilisées en suggestion. */
export function ChampFonction() {
  const id = React.useId();
  const fonctions = useLecture<{ items: { name: string }[] }>(
    "/staff/functions",
  );
  return (
    <Champ
      nom="function_title"
      libelle="Fonction"
      aide="Par exemple Enseignant, Secrétaire, Gardien."
    >
      {(controle) => (
        <>
          <Input {...controle} list={id} autoComplete="off" />
          <datalist id={id}>
            {(fonctions.data?.items ?? []).map(({ name }) => (
              <option key={name} value={name} />
            ))}
          </datalist>
        </>
      )}
    </Champ>
  );
}

export function ChampsIdentite() {
  return (
    <>
      <RangeeChamps>
        <ChampTexte nom="last_name" libelle="Nom" />
        <ChampTexte nom="middle_name" libelle="Post-nom" facultatif />
      </RangeeChamps>
      <ChampTexte nom="first_name" libelle="Prénom" />
      <RangeeChamps>
        <ChampSegmente
          nom="gender"
          libelle="Sexe"
          facultatif
          segments={[
            { valeur: "F", libelle: "Féminin" },
            { valeur: "M", libelle: "Masculin" },
          ]}
        />
        <ChampDate
          nom="birth_date"
          libelle="Date de naissance"
          max={aujourdhui()}
          facultatif
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte
          nom="phone"
          libelle="Téléphone"
          type="tel"
          inputMode="tel"
          facultatif
        />
        <ChampTexte nom="email" libelle="E-mail" type="email" facultatif />
      </RangeeChamps>
      <ChampZoneTexte nom="address" libelle="Adresse" lignes={2} facultatif />
    </>
  );
}

function SectionEnseignement() {
  const enseigne = useWatch({ name: "enseigne" }) === true;
  return (
    <SectionPage titre="Enseignement">
      <ChampInterrupteur
        nom="enseigne"
        libelle="Cette personne enseigne"
        aide="Elle pourra recevoir des cours et être titulaire d'une classe."
      />
      {enseigne ? (
        <div className="flex flex-col gap-4">
          <ChampSegmente
            nom="teacher_type"
            libelle="Niveau enseigné"
            segments={SEGMENTS_TYPE_ENSEIGNANT}
          />
          <ChampZoneTexte
            nom="qualifications"
            libelle="Diplômes et qualifications"
            lignes={3}
            facultatif
          />
        </div>
      ) : null}
    </SectionPage>
  );
}

function SectionContrat({ peutActiver }: { peutActiver: boolean }) {
  const avecContrat = useWatch({ name: "avec_contrat" }) === true;
  return (
    <SectionPage titre="Contrat">
      <ChampInterrupteur
        nom="avec_contrat"
        libelle="Saisir le contrat maintenant"
        aide="Il peut aussi être ajouté plus tard, depuis la fiche."
      />
      {avecContrat ? (
        <div className="flex flex-col gap-4">
          <ChampsContrat />
          {peutActiver ? (
            <ChampCase
              nom="activate"
              libelle="Mettre le contrat en vigueur"
              aide="Sinon, il reste un brouillon modifiable."
            />
          ) : null}
        </div>
      ) : null}
    </SectionPage>
  );
}

export function FormulaireCreation() {
  const router = useRouter();
  const { tenant } = useSession();
  const { peut } = usePermissions();
  const peutActiver = peut("contract.update");
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      last_name: "",
      middle_name: "",
      first_name: "",
      gender: "",
      birth_date: "",
      phone: "",
      email: "",
      address: "",
      function_title: "",
      hire_date: aujourdhui(),
      employee_number: "",
      user_id: "",
      enseigne: false,
      teacher_type: "",
      qualifications: "",
      avec_contrat: false,
      contract_type_id: "",
      start_date: aujourdhui(),
      end_date: "",
      weekly_hours: "",
      base_salary: "",
      currency: tenant.base_currency,
      activate: peutActiver,
    },
  });
  const creer = useEcriture<Saisie & ChoixIdentite, Employe>({
    chemin: "/staff/employees",
    corps: enCorps,
    invalide: ["/staff"],
    succes: (employe) =>
      `${employe.display_name} est enregistré sous le numéro ${employe.employee_number}.`,
    apresSucces: (employe) => router.push(`/personnel/${employe.id}`),
  });
  const { envoyer, dialogue } = useCreationSansDoublon<Saisie>(
    creer.mutateAsync,
  );
  useAvertissementSortie(formulaire.formState.isDirty && !creer.isSuccess);

  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={envoyer}
        correspondances={CORRESPONDANCES}
        className="gap-8"
      >
        <SectionPage titre="Identité" className="gap-4">
          <ChampsIdentite />
        </SectionPage>
        <SectionPage titre="Poste" className="gap-4">
          <ChampFonction />
          <RangeeChamps>
            <ChampDate nom="hire_date" libelle="Date d'embauche" />
            <ChampTexte
              nom="employee_number"
              libelle="Numéro d'employé"
              aide="Vide, il est attribué automatiquement."
              facultatif
            />
          </RangeeChamps>
        </SectionPage>
        {peut("teacher.manage") ? <SectionEnseignement /> : null}
        {peut("contract.create") ? (
          <SectionContrat peutActiver={peutActiver} />
        ) : null}
        {peut("user.read") ? (
          <SectionPage titre="Compte de connexion">
            <ChampRecherche<Compte>
              nom="user_id"
              libelle="Compte existant"
              aide="Un employé peut travailler et être payé sans compte."
              facultatif
              chemin="/staff/accounts"
              parametres={{ available: true }}
              cleDe={(compte) => compte.user_id}
              libelleDe={(compte) => compte.email}
              detailDe={(compte) => compte.roles.join(", ")}
              invite="Rechercher une adresse e-mail"
              aucun="Aucun compte libre ne correspond."
            />
          </SectionPage>
        ) : null}
        <BarreActions>
          <ActionsFormulaire
            libelle="Enregistrer l'employé"
            desactive={creer.isSuccess}
            surAnnulation={() => router.push("/personnel")}
          />
        </BarreActions>
      </Formulaire>
      {dialogue}
    </>
  );
}

export function EcranCreationEmploye() {
  const { peut } = usePermissions();
  if (!peut("employee.create")) return <AccesRefuse />;
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage titre="Nouvel employé" />
      <FormulaireCreation />
    </CorpsPage>
  );
}
