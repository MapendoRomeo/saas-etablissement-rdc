"use client";

import { useWatch } from "react-hook-form";
import { z } from "zod";
import { Pencil } from "lucide-react";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import type { Numerotation } from "@/features/tenant/types";
import { useDialogue } from "@/features/tenant/use-dialogue";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const CHEMIN = "/school/numbering";

/** Année portée par l'exemple de l'API, ou l'année en cours. */
function anneeExemple(numerotation: Numerotation): string {
  return (
    /-(\d{4})-\d+$/.exec(numerotation.example)?.[1] ??
    String(new Date().getFullYear())
  );
}

/** Même mise en forme que la fonction `prochain_numero` de la base. */
export function formaterNumero(
  prefixe: string,
  annee: string | null,
  remplissage: number,
  rang: number,
): string {
  return [prefixe, annee, String(rang).padStart(remplissage, "0")]
    .filter(Boolean)
    .join("-");
}

export function SectionNumerotations() {
  const { peut } = usePermissions();
  const modifiable = peut("tenant.settings.update");
  const lecture = useLecture<{ items: Numerotation[] }>(CHEMIN);
  const edition = useDialogue<Numerotation>();
  return (
    <SectionPage
      titre="Numérotations"
      aide="Le format des matricules, des reçus et des bulletins. Un changement vaut pour les numéros à venir."
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les numérotations n'ont pas pu être chargées."
        chargement={
          <SkeletonTable rows={10} label="Chargement des numérotations…" />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Numérotations des documents"
            lignes={items}
            cle={(n) => n.document_type}
            colonnes={[
              { cle: "label", titre: "Document", rendu: (n) => n.label },
              {
                cle: "example",
                titre: "Prochain numéro",
                rendu: (n) => <span className="font-mono">{n.example}</span>,
              },
              {
                cle: "per_year",
                titre: "Séquence",
                secondaire: true,
                mobile: "masquee",
                rendu: (n) =>
                  n.per_year ? "Recommence chaque année" : "Continue",
              },
              {
                cle: "issued_count",
                titre: "Déjà attribués",
                alignement: "droite",
                mobile: "masquee",
                rendu: (n) => n.issued_count,
              },
            ]}
            actions={
              modifiable
                ? (n) => (
                    <Button
                      variant="ghost"
                      size="icone"
                      aria-label={`Modifier le format : ${n.label}`}
                      onClick={() => edition.ouvrir(n)}
                    >
                      <Pencil aria-hidden="true" className="size-4.5" />
                    </Button>
                  )
                : undefined
            }
          />
        )}
      </EtatLecture>
      <Sheet
        open={edition.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) edition.fermer();
        }}
      >
        {edition.objet ? (
          <SheetContent titre={edition.objet.label}>
            <FormulaireNumerotation
              numerotation={edition.objet}
              surFin={edition.fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </SectionPage>
  );
}

const schemaNumerotation = z.object({
  prefix: z
    .string()
    .trim()
    .toUpperCase()
    .regex(
      /^[A-Z0-9]{1,10}$/,
      "Indiquez de 1 à 10 lettres sans accent ou chiffres.",
    ),
  padding: choixRequis("Choisissez le nombre de chiffres."),
  per_year: z.boolean(),
});

function Apercu({ numerotation }: { numerotation: Numerotation }) {
  const [prefix, padding, perYear] = useWatch({
    name: ["prefix", "padding", "per_year"],
  }) as [string, string, boolean];
  return (
    <p role="status" className="text-small text-texte-2">
      Prochain numéro :{" "}
      <span className="font-mono text-texte-1">
        {formaterNumero(
          prefix.trim().toUpperCase() || "…",
          perYear ? anneeExemple(numerotation) : null,
          Number(padding),
          perYear ? numerotation.next_yearly : numerotation.next_continuous,
        )}
      </span>
    </p>
  );
}

function FormulaireNumerotation({
  numerotation,
  surFin,
}: {
  numerotation: Numerotation;
  surFin: () => void;
}) {
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema: schemaNumerotation,
    valeurs: {
      prefix: numerotation.prefix,
      padding: String(numerotation.padding),
      per_year: numerotation.per_year,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaNumerotation>>({
    methode: "PUT",
    chemin: CHEMIN,
    corps: ({ prefix, padding, per_year }) => ({
      items: [
        {
          document_type: numerotation.document_type,
          prefix,
          padding: Number(padding),
          per_year,
          version: numerotation.version,
        },
      ],
    }),
    invalide: [CHEMIN],
    succes: "Format enregistré.",
    apresSucces: surFin,
  });
  const { issued_count: attribues } = numerotation;
  return (
    <div className="flex flex-col gap-4">
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={() => {
          void invalider(CHEMIN);
          surFin();
        }}
      />
      <Formulaire
        formulaire={formulaire}
        surEnvoi={enregistrer.mutateAsync}
        correspondances={{
          "items.0.prefix": "prefix",
          "items.0.padding": "padding",
        }}
      >
        <div className="flex flex-col gap-4">
          <ChampTexte
            nom="prefix"
            libelle="Préfixe"
            className="md:max-w-60"
            maxLength={10}
          />
          <ChampChoix
            nom="padding"
            libelle="Nombre de chiffres"
            aide="Le rang est complété par des zéros."
            className="md:max-w-60"
            options={[3, 4, 5, 6, 7, 8, 9].map((n) => ({
              valeur: String(n),
              libelle: `${n} chiffres`,
            }))}
          />
          <ChampInterrupteur
            nom="per_year"
            libelle="Recommencer chaque année"
            aide="Le numéro porte l'année et la séquence repart de 1."
          />
          <Apercu numerotation={numerotation} />
          {attribues > 0 ? (
            <p className="text-small text-texte-2">
              {attribues === 1
                ? "Le numéro déjà attribué garde son format."
                : `Les ${attribues} numéros déjà attribués gardent leur format.`}
            </p>
          ) : null}
        </div>
        <ActionsFormulaire
          libelle="Enregistrer le format"
          surAnnulation={surFin}
        />
      </Formulaire>
    </div>
  );
}
