"use client";

/** Fiche d'un employé : identité, contrats, affectations, compte. */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  dateOptionnelle,
  dateRequise,
  emailOptionnel,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  DialogueStatut,
  transitionsDepuis,
} from "@/features/personnel/dialogue-statut";
import {
  ChampFonction,
  ChampsIdentite,
} from "@/features/personnel/ecran-creation";
import { EmisPourUnEmploye } from "@/features/documents/documents-emis";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { HistoriqueDePaie } from "@/features/paie/historique";
import { STATUTS_EMPLOYE } from "@/features/personnel/libelles";
import { SectionProfilEnseignant } from "@/features/personnel/profil-enseignant";
import { ReperesEmploye } from "@/features/personnel/reperes-employe";
import { SectionCharge } from "@/features/personnel/section-charge";
import { SectionCompte } from "@/features/personnel/section-compte";
import { SectionContrats } from "@/features/personnel/section-contrats";
import type { Employe, StatutEmploye } from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatLongDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

const schemaIdentite = z.object({
  last_name: texteRequis("Indiquez le nom.", 100),
  middle_name: texteOptionnel(100),
  first_name: texteRequis("Indiquez le prénom.", 100),
  gender: z.string().transform((valeur) => valeur || null),
  birth_date: dateOptionnelle(),
  birth_place: texteOptionnel(120),
  nationality: texteOptionnel(80),
  phone: texteOptionnel(30),
  email: emailOptionnel(),
  address: texteOptionnel(300),
  employee_number: texteRequis("Indiquez le numéro d'employé.", 30),
  function_title: texteRequis("Indiquez la fonction.", 120),
  hire_date: dateRequise("Indiquez la date d'embauche."),
});

function FormulaireIdentite({
  employe,
  surFin,
}: {
  employe: Employe;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaIdentite,
    valeurs: {
      last_name: employe.person.last_name,
      middle_name: employe.person.middle_name ?? "",
      first_name: employe.person.first_name,
      gender: employe.gender ?? "",
      birth_date: employe.birth_date ?? "",
      birth_place: employe.birth_place ?? "",
      nationality: employe.nationality ?? "",
      phone: employe.phone ?? "",
      email: employe.email ?? "",
      address: employe.address ?? "",
      employee_number: employe.employee_number,
      function_title: employe.function_title,
      hire_date: employe.hire_date,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaIdentite>, Employe>({
    methode: "PUT",
    chemin: `/staff/employees/${employe.id}`,
    corps: (saisie) => ({ ...saisie, version: employe.version }),
    invalide: ["/staff"],
    succes: "Fiche enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampsIdentite />
      <RangeeChamps>
        <ChampTexte nom="birth_place" libelle="Lieu de naissance" facultatif />
        <ChampTexte nom="nationality" libelle="Nationalité" facultatif />
      </RangeeChamps>
      <ChampFonction />
      <RangeeChamps>
        <ChampDate nom="hire_date" libelle="Date d'embauche" />
        <ChampTexte
          nom="employee_number"
          libelle="Numéro d'employé"
          aide="Les fiches de paie déjà émises gardent l'ancien."
        />
      </RangeeChamps>
      <ActionsFormulaire
        libelle="Enregistrer la fiche"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function StatutFiche({ statut }: { statut: StatutEmploye }) {
  const { libelle, ton, icone } = STATUTS_EMPLOYE[statut];
  return ton && icone ? (
    <StatusBadge tone={ton} icon={icone}>
      {libelle}
    </StatusBadge>
  ) : (
    libelle
  );
}

function Fiche({ employe }: { employe: Employe }) {
  const { peut, peutUn } = usePermissions();
  const [modification, setModification] = React.useState(false);
  const [vers, setVers] = React.useState<StatutEmploye | null>(null);
  const enActivite =
    employe.status === "active" || employe.status === "on_leave";
  const etatCivil = employe.birth_date !== undefined;

  return (
    <>
      <EntetePage
        titre={employe.display_name}
        avant={
          <Initiales
            nom={employe.display_name}
            taille="lg"
            className="max-md:hidden"
          />
        }
        contexte={[
          <span key="fonction" className="font-semibold text-texte-1">
            {employe.function_title}
          </span>,
          <span key="numero" className="tabular">
            {employe.employee_number}
          </span>,
          <StatutFiche key="statut" statut={employe.status} />,
          employe.status_reason,
        ]}
        actions={
          <>
            {peut("employee.update") && employe.status !== "archived" ? (
              <Button variant="secondary" onClick={() => setModification(true)}>
                Modifier la fiche
              </Button>
            ) : null}
            <MenuActions
              contour
              libelle={`Changer le statut de ${employe.display_name}`}
              actions={transitionsDepuis(employe.status).map(
                ({ vers: cible, transition }) =>
                  peut(transition.permission) && {
                    libelle: transition.libelle,
                    destructive: transition.destructive,
                    surChoix: () => setVers(cible),
                  },
              )}
            />
          </>
        }
      />

      <ReperesEmploye employe={employe} avecContrat={peut("contract.read")} />

      <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_320px] xl:gap-12">
        <div className="flex min-w-0 flex-col gap-8">
          <SectionPage titre="Identité">
            <ListeDefinitions
              elements={[
                ...(etatCivil
                  ? [
                      {
                        libelle: "Date de naissance",
                        valeur: employe.birth_date
                          ? formatLongDate(employe.birth_date)
                          : null,
                      },
                      {
                        libelle: "Lieu de naissance",
                        valeur: employe.birth_place,
                      },
                      { libelle: "Nationalité", valeur: employe.nationality },
                      {
                        libelle: "Sexe",
                        valeur:
                          employe.gender === "F"
                            ? "Féminin"
                            : employe.gender === "M"
                              ? "Masculin"
                              : null,
                      },
                    ]
                  : []),
                { libelle: "Téléphone", valeur: employe.phone },
                { libelle: "E-mail", valeur: employe.email },
                ...(etatCivil
                  ? [{ libelle: "Adresse", valeur: employe.address }]
                  : []),
                {
                  libelle: employe.end_date ? "Dans l'école" : "Embauche",
                  valeur: employe.end_date
                    ? `Du ${formatDate(employe.hire_date)} au ${formatDate(employe.end_date)}`
                    : formatLongDate(employe.hire_date),
                },
                ...(employe.is_guardian
                  ? [
                      {
                        libelle: "Autre lien",
                        valeur: "Également parent ou tuteur d'élève",
                      },
                    ]
                  : []),
              ]}
            />
          </SectionPage>
          {peut("contract.read") ? <SectionContrats employe={employe} /> : null}
          <HistoriqueDePaie employe={employe.id} />
          {employe.teacher && peutUn(["teacher.read", "assignment.manage"]) ? (
            <SectionCharge
              enseignant={employe.teacher.id}
              nom={employe.display_name}
            />
          ) : null}
          <DocumentsLies
            type="employee"
            id={employe.id}
            libelle={employe.display_name}
          />
          <EmisPourUnEmploye id={employe.id} />
        </div>
        <div className="flex min-w-0 flex-col gap-8">
          <SectionCompte employe={employe} />
          <SectionProfilEnseignant
            profil={employe.teacher}
            employe={{ id: employe.id, enActivite }}
          />
        </div>
      </div>

      <Sheet open={modification} onOpenChange={setModification}>
        <SheetContent titre="Modifier la fiche">
          <FormulaireIdentite
            employe={employe}
            surFin={() => setModification(false)}
          />
        </SheetContent>
      </Sheet>
      <DialogueStatut
        employe={employe}
        vers={vers}
        surFermeture={() => setVers(null)}
      />
    </>
  );
}

export function EcranFicheEmploye({ id }: { id: string }) {
  const lecture = useLecture<Employe>(`/staff/employees/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Fiche employé" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="Cette fiche n'a pas pu être ouverte."
      >
        {(employe) => <Fiche employe={employe} />}
      </EtatLecture>
    </CorpsPage>
  );
}
