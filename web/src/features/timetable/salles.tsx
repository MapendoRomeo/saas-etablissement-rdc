"use client";

import * as React from "react";
import { z } from "zod";
import {
  BookOpen,
  DoorOpen,
  Dumbbell,
  FlaskConical,
  Monitor,
  Presentation,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  choixOptionnel,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM, Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { parseLocalizedNumber } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import type { ListeSalles, Salle, TypeSalle } from "./types";

const TYPES: Record<TypeSalle, string> = {
  classroom: "Salle de classe",
  laboratory: "Laboratoire",
  computer: "Salle informatique",
  workshop: "Atelier",
  sports: "Sport",
  library: "Bibliothèque",
  other: "Autre",
};

const ICONES: Record<TypeSalle, LucideIcon> = {
  classroom: Presentation,
  laboratory: FlaskConical,
  computer: Monitor,
  workshop: Wrench,
  sports: Dumbbell,
  library: BookOpen,
  other: DoorOpen,
};

/** Le nom d'une salle, précédé du signe de son usage. */
function NomSalle({ salle }: { salle: Salle }) {
  const Icone = ICONES[salle.room_type];
  return (
    <span className="flex items-center gap-3">
      <span
        aria-hidden="true"
        className="flex size-9 shrink-0 items-center justify-center rounded-full bg-brume text-encre-brume"
      >
        <Icone strokeWidth={1.75} className="size-4.5" />
      </span>
      <span className="font-semibold">{salle.name}</span>
    </span>
  );
}

const schema = z.object({
  code: texteRequis("Indiquez un code court, par exemple B12.", 20),
  name: texteRequis("Indiquez le nom de la salle.", 100),
  room_type: choixRequis("Choisissez un type de salle."),
  campus_id: choixOptionnel(),
  capacity: z
    .string()
    .refine((saisie) => {
      if (saisie.trim() === "") return true;
      const places = parseLocalizedNumber(saisie);
      return (
        places !== null &&
        Number.isInteger(places) &&
        places >= 1 &&
        places <= 2000
      );
    }, "Indiquez un nombre de places entre 1 et 2000.")
    .transform((saisie) => parseLocalizedNumber(saisie)),
  active: z.boolean(),
});

type SaisieSalle = z.output<typeof schema> & { version?: number };

function FormulaireSalle({
  salle,
  sites,
  surFin,
}: {
  salle: Salle | null;
  sites: ListeSalles["campuses"];
  surFin: () => void;
}) {
  // Le code n'est unique que sur un site : sans ce choix, une école d'un seul
  // site créerait un double de sa salle, rattaché à aucun.
  const siteUnique = sites.length === 1 ? sites[0]?.id : undefined;
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      code: salle?.code ?? "",
      name: salle?.name ?? "",
      room_type: salle?.room_type ?? "classroom",
      campus_id: (salle ? salle.campus?.id : siteUnique) ?? "",
      capacity: salle?.capacity ? String(salle.capacity) : "",
      active: salle?.active ?? true,
    },
  });
  const enregistrer = useEcriture<SaisieSalle, Salle>({
    methode: salle ? "PUT" : "POST",
    chemin: salle ? `/timetable/rooms/${salle.id}` : "/timetable/rooms",
    invalide: ["/timetable"],
    succes: (reponse) => `${reponse.name} enregistrée.`,
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(valeurs) =>
        enregistrer.mutateAsync(
          salle ? { ...valeurs, version: salle.version } : valeurs,
        )
      }
    >
      <ChampTexte nom="name" libelle="Nom" maxLength={100} />
      <ChampTexte
        nom="code"
        libelle="Code"
        aide="Unique sur le site, par exemple B12."
        maxLength={20}
      />
      <ChampChoix
        nom="room_type"
        libelle="Type"
        options={Object.entries(TYPES).map(([valeur, libelle]) => ({
          valeur,
          libelle,
        }))}
      />
      {sites.length > 0 ? (
        <ChampChoix
          nom="campus_id"
          libelle="Site"
          facultatif
          invite="Aucun site"
          optionVide="Aucun site"
          options={sites.map((site) => ({ valeur: site.id, libelle: site.name }))}
        />
      ) : null}
      <ChampTexte
        nom="capacity"
        libelle="Nombre de places"
        facultatif
        inputMode="numeric"
      />
      {salle ? (
        <ChampInterrupteur
          nom="active"
          libelle="Salle disponible"
          aide="Une salle indisponible n'est plus proposée pour planifier un cours."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la salle"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function Salles() {
  const { peut } = usePermissions();
  const gerable = peut("academic.timetable_slot.manage");
  const lecture = useLecture<ListeSalles>("/timetable/rooms");
  const [edition, setEdition] = React.useState<Salle | "nouvelle" | null>(null);
  const ajouter = gerable ? (
    <Button onClick={() => setEdition("nouvelle")}>Ajouter une salle</Button>
  ) : null;
  const salle = edition === "nouvelle" ? null : edition;
  const vide = lecture.data?.items.length === 0;
  return (
    <SectionPage
      titre="Salles"
      actions={lecture.data && !vide ? ajouter : null}
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les salles n'ont pas pu être chargées."
        chargement={<SkeletonTable rows={6} label="Chargement des salles…" />}
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            icon={DoorOpen}
            title="Aucune salle n'est enregistrée."
            description="Les salles sont facultatives : elles évitent de réserver deux fois un laboratoire ou un atelier."
            action={ajouter}
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Salles de l'établissement"
            className={SOUS_LE_NOM}
            lignes={items}
            cle={(s) => s.id}
            actions={
              gerable
                ? (s) => (
                    <MenuActions
                      libelle={`Actions pour ${s.name}`}
                      actions={[
                        { libelle: "Modifier", surChoix: () => setEdition(s) },
                        {
                          libelle: "Voir l'occupation",
                          href: `/scolarite/emploi-du-temps?vue=salle&id=${s.id}`,
                        },
                      ]}
                    />
                  )
                : undefined
            }
            colonnes={[
              {
                cle: "name",
                titre: "Salle",
                rendu: (s) => <NomSalle salle={s} />,
              },
              { cle: "code", titre: "Code", rendu: (s) => s.code },
              {
                cle: "room_type",
                titre: "Type",
                rendu: (s) => TYPES[s.room_type],
              },
              {
                cle: "campus",
                titre: "Site",
                secondaire: true,
                mobile: "masquee",
                rendu: (s) => s.campus?.name ?? "—",
              },
              {
                cle: "capacity",
                titre: "Places",
                alignement: "droite",
                mobile: "precision",
                rendu: (s) => s.capacity ?? "—",
              },
              {
                cle: "planned_sessions",
                titre: "Séances publiées",
                alignement: "droite",
                mobile: "masquee",
                // Sur deux lignes, l'en-tête tient à 768 px.
                className: "whitespace-normal",
                rendu: (s) => s.planned_sessions,
              },
              {
                cle: "active",
                titre: "État",
                mobile: "valeur",
                className: "md:pl-6",
                rendu: (s) => (
                  <Statut>{s.active ? "Disponible" : "Indisponible"}</Statut>
                ),
              },
            ]}
          />
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setEdition(null);
        }}
      >
        <SheetContent titre={salle ? salle.name : "Ajouter une salle"}>
          <FormulaireSalle
            salle={salle}
            sites={lecture.data?.campuses ?? []}
            surFin={() => setEdition(null)}
          />
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
