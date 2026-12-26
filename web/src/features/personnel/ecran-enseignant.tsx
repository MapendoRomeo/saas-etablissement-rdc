"use client";

/**
 * Fiche d'un enseignant pour qui ne lit pas les employés (préfet, directeur
 * des études), et pour les enseignants sans fiche d'employé.
 */

import Link from "next/link";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { SectionProfilEnseignant } from "@/features/personnel/profil-enseignant";
import { SectionCharge } from "@/features/personnel/section-charge";
import { SectionCompteEnseignant } from "@/features/personnel/section-compte";
import type { Enseignant } from "@/features/personnel/types";
import { useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

export function EcranFicheEnseignant({ id }: { id: string }) {
  const { peut } = usePermissions();
  const lecture = useLecture<Enseignant>(`/staff/teachers/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Fiche enseignant" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="Cette fiche n'a pas pu être ouverte."
      >
        {(enseignant) => (
          <>
            <EntetePage
              titre={enseignant.display_name}
              contexte={[
                <span key="code" className="font-mono">
                  {enseignant.code}
                </span>,
                enseignant.employee ? "Employé" : "Bénévole ou intervenant",
                enseignant.assignable
                  ? "Actif"
                  : "Ne reçoit plus de cours actuellement",
              ]}
              actions={
                enseignant.employee && peut("employee.read") ? (
                  <Button asChild variant="secondary">
                    <Link href={`/personnel/${enseignant.employee.id}`}>
                      Ouvrir la fiche d&apos;employé
                    </Link>
                  </Button>
                ) : null
              }
            />
            <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_320px]">
              <SectionCharge
                enseignant={enseignant.id}
                nom={enseignant.display_name}
              />
              <div className="flex flex-col gap-8 xl:border-l xl:border-separateur xl:pl-6">
                <SectionProfilEnseignant
                  profil={enseignant}
                  employe={
                    enseignant.employee
                      ? {
                          id: enseignant.employee.id,
                          enActivite: enseignant.assignable,
                        }
                      : undefined
                  }
                />
                {enseignant.contact ? (
                  <SectionPage titre="Coordonnées">
                    <ListeDefinitions
                      elements={[
                        {
                          libelle: "Téléphone",
                          valeur: enseignant.contact.phone,
                        },
                        { libelle: "E-mail", valeur: enseignant.contact.email },
                        {
                          libelle: "Adresse",
                          valeur: enseignant.contact.address,
                        },
                      ]}
                    />
                  </SectionPage>
                ) : null}
                <SectionCompteEnseignant enseignant={enseignant} />
              </div>
            </div>
          </>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}
