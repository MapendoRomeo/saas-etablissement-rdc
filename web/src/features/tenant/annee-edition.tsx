"use client";

import { useRouter } from "next/navigation";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import {
  FormulaireCalendrier,
  depuisAnnee,
  depuisModele,
  type SaisieCalendrier,
} from "@/features/tenant/calendrier-formulaire";
import { STATUTS_ANNEE } from "@/features/tenant/libelles";
import { LECTURES_CALENDRIER } from "@/features/tenant/periodes";
import type { Annee, ModeleAnnee } from "@/features/tenant/types";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const LISTE = "/configuration/annees";
const adresse = (annee: Annee) => `${LISTE}?voir=${annee.id}`;

const chargement = (
  <SkeletonTable rows={7} columns={3} label="Chargement du calendrier…" />
);

/** Nouvelle année, avec un calendrier proposé et modifiable. */
export function EcranNouvelleAnnee() {
  const { peut } = usePermissions();
  return peut("academic.year.manage") ? <NouvelleAnnee /> : <AccesRefuse />;
}

function NouvelleAnnee() {
  const router = useRouter();
  const modele = useLecture<ModeleAnnee>("/academics/years/template", {
    fraicheur: Infinity,
  });
  const creer = useEcriture<SaisieCalendrier, Annee>({
    chemin: "/academics/years",
    invalide: LECTURES_CALENDRIER,
    succes: ({ name }) => `L'année ${name} est créée. Activez-la à la rentrée.`,
    apresSucces: (annee) => router.push(adresse(annee)),
  });
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre="Préparer une année scolaire"
        contexte="Dates proposées, à ajuster selon le calendrier officiel."
      />
      <EtatLecture
        lecture={modele}
        chargement={chargement}
        titreErreur="Le calendrier proposé n'a pas pu être chargé."
      >
        {(proposition) => (
          <FormulaireCalendrier
            valeurs={depuisModele(proposition)}
            libelle="Créer l'année"
            surEnvoi={creer.mutateAsync}
            surAnnulation={() => router.push(LISTE)}
          />
        )}
      </EtatLecture>
    </CorpsPage>
  );
}

export function EcranCalendrier({ id }: { id: string }) {
  const { peut } = usePermissions();
  return peut("academic.year.manage") ? (
    <CalendrierAnnee id={id} />
  ) : (
    <AccesRefuse />
  );
}

function CalendrierAnnee({ id }: { id: string }) {
  const lecture = useLecture<Annee>(`/academics/years/${id}`);
  const annee = lecture.data;
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre={annee ? `Calendrier ${annee.name}` : "Calendrier"}
        contexte={annee ? STATUTS_ANNEE[annee.status] : undefined}
      />
      <EtatLecture
        lecture={lecture}
        chargement={chargement}
        titreErreur="Le calendrier n'a pas pu être chargé."
      >
        {(valeurs) => (
          <EditionCalendrier
            key={[valeurs, ...valeurs.periods].map((v) => v.version).join("-")}
            annee={valeurs}
            surRechargement={() => void lecture.refetch()}
          />
        )}
      </EtatLecture>
    </CorpsPage>
  );
}

function EditionCalendrier({
  annee,
  surRechargement,
}: {
  annee: Annee;
  surRechargement: () => void;
}) {
  const router = useRouter();
  const enregistrer = useEcriture<SaisieCalendrier, Annee>({
    methode: "PUT",
    chemin: `/academics/years/${annee.id}`,
    corps: (saisie) => ({ ...saisie, version: annee.version }),
    invalide: LECTURES_CALENDRIER,
    succes: "Calendrier enregistré.",
    apresSucces: (reponse) => router.push(adresse(reponse)),
  });
  if (annee.status === "closed" || annee.status === "archived") {
    return (
      <Alerte titre="Cette année est clôturée.">
        Son calendrier ne se modifie plus. Rouvrez l&apos;année depuis la liste
        des années scolaires pour le corriger.
      </Alerte>
    );
  }
  return (
    <>
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={surRechargement}
      />
      <FormulaireCalendrier
        valeurs={depuisAnnee(annee)}
        libelle="Enregistrer le calendrier"
        surEnvoi={enregistrer.mutateAsync}
        surAnnulation={() => router.push(adresse(annee))}
      />
    </>
  );
}
