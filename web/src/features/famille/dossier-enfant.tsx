"use client";

/**
 * Dossier d'un enfant (UX-PAR-02 à 06). Changement d'enfant en tête de page ;
 * chaque rubrique ne charge ses données qu'à son ouverture.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { AbsencesDeLEnfant } from "@/features/famille/absences-enfant";
import {
  lienEnfant,
  useEnfants,
  type OngletEnfant,
} from "@/features/famille/accueil-famille";
import { BulletinsDeLEnfant } from "@/features/famille/bulletins-enfant";
import { Cahier } from "@/features/famille/cahier";
import { DocumentsDeLEnfant } from "@/features/famille/documents-enfant";
import { HorairesDeLEnfant } from "@/features/famille/horaires-enfant";
import { NotesDeLEnfant } from "@/features/famille/notes-enfant";
import { PaiementsDeLEnfant } from "@/features/famille/paiements-enfant";
import type { Enfant } from "@/features/famille/types";
import { useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

const PARENT = { href: "/famille", libelle: "Mes enfants" };

/** Un geste pour passer d'un enfant à l'autre, en gardant la rubrique. */
function ChangerDEnfant({
  enfants,
  courant,
}: {
  enfants: readonly Enfant[];
  courant: string;
}) {
  const onglet = useSearchParams().get("onglet") as OngletEnfant | null;
  const prenoms = enfants.map(({ student }) => student.first_name);
  const distincts = new Set(prenoms).size === prenoms.length;
  return (
    <nav aria-label="Changer d'enfant" className="px-0.5 pt-1.5">
      <ul className="flex flex-wrap gap-1">
        {enfants.map(({ student }) => {
          const actif = student.id === courant;
          return (
            <li key={student.id}>
              <Link
                href={lienEnfant(student.id, onglet ?? undefined)}
                replace
                aria-current={actif ? "page" : undefined}
                className={cn(
                  "inline-flex min-h-11 items-center gap-2 rounded-full py-1 pr-3.5 pl-2 text-small transition-colors",
                  actif
                    ? "bg-fond font-semibold text-texte-1"
                    : "font-medium hover:bg-fond/50",
                )}
              >
                {/* Cerclées : deux enfants peuvent avoir la même couleur. */}
                <Initiales
                  nom={student.display_name}
                  taille="sm"
                  className="ring-2 ring-fond"
                />
                {distincts ? student.first_name : student.display_name}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}

export function DossierEnfant({ eleveId }: { eleveId: string }) {
  const { profiles } = useSession();
  const lecture = useEnfants();
  const enfants = lecture.data?.items ?? [];
  const enfant = enfants.find(({ student }) => student.id === eleveId);

  // La rubrique ouverte par un lien direct peut être hors de l'écran.
  React.useEffect(() => {
    document
      .querySelector('[role="tab"][data-state="active"]')
      ?.scrollIntoView({ inline: "center", block: "nearest" });
  }, [eleveId]);

  if (lecture.data && !enfant) {
    return (
      <CorpsPage largeur="fiche">
        <EntetePage titre="Dossier introuvable" parent={PARENT} />
        <EmptyState
          title="Ce dossier n'est pas accessible avec votre compte."
          description="Si votre lien avec cet élève vient d'être créé ou modifié, adressez-vous au secrétariat de l'école."
          action={
            <Button asChild variant="secondary">
              <Link href="/famille">Voir mes enfants</Link>
            </Button>
          }
        />
      </CorpsPage>
    );
  }

  const soiMeme = profiles.student_id === eleveId;
  // Un tuteur voit les finances ; l'élève, seulement si son rôle le prévoit.
  const finances = enfant ? enfant.balances !== null : !soiMeme;
  const onglets = [
    {
      cle: "notes",
      libelle: "Notes",
      contenu: <NotesDeLEnfant eleveId={eleveId} />,
    },
    {
      cle: "bulletins",
      libelle: "Bulletins",
      contenu: <BulletinsDeLEnfant eleveId={eleveId} />,
    },
    {
      cle: "absences",
      libelle: "Absences",
      contenu: <AbsencesDeLEnfant eleveId={eleveId} enfant={enfant} />,
    },
    {
      cle: "horaires",
      libelle: "Emploi du temps",
      contenu: <HorairesDeLEnfant eleveId={eleveId} />,
    },
    ...(finances
      ? [
          {
            cle: "paiements",
            libelle: "Paiements",
            contenu: <PaiementsDeLEnfant eleveId={eleveId} />,
          },
        ]
      : []),
    {
      cle: "documents",
      libelle: "Documents",
      contenu: <DocumentsDeLEnfant eleveId={eleveId} />,
    },
  ];

  const nom = enfant?.student.display_name;
  const entete = (
    <EntetePage
      titre={nom ?? "Dossier de l'élève"}
      avant={nom ? <Initiales nom={nom} taille="lg" /> : undefined}
      parent={PARENT}
      contexte={
        enfant ? (
          // Le matricule passe seul à la ligne, sans point médian orphelin.
          <span className="flex flex-wrap gap-x-4 gap-y-0.5">
            <span>
              {[enfant.class?.display_name ?? "Sans classe", enfant.year?.name]
                .filter(Boolean)
                .join(" · ")}
            </span>
            <span className="tabular">{enfant.student.matricule}</span>
          </span>
        ) : undefined
      }
    />
  );

  return (
    <CorpsPage largeur="fiche">
      {nom ? (
        <Cahier nom={nom} etiquette={entete}>
          {enfants.length > 1 ? (
            <ChangerDEnfant enfants={enfants} courant={eleveId} />
          ) : null}
        </Cahier>
      ) : (
        entete
      )}
      <Onglets libelle="Rubriques du dossier" onglets={onglets} />
    </CorpsPage>
  );
}
