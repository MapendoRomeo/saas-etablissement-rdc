"use client";

/**
 * Configuration de l'encaissement (US-13-01) : modes de paiement, caisses et
 * catégories de dépenses. Un élément déjà utilisé se désactive, il ne change
 * plus de nature.
 */

import * as React from "react";
import { Ban, Plus } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampChoix,
  ChampInterrupteur,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixOptionnel,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import {
  DEVISES,
  GENRES_MODE,
  nomsCaissiers,
} from "@/features/cash/affichage";
import type {
  Caisse,
  Caissier,
  CategorieDepense,
  GenreMode,
  ModePaiement,
} from "@/features/cash/types";

/** `null` : fermée ; `"nouveau"` : création ; sinon l'élément modifié. */
type Edition<T> = T | "nouveau" | null;

export function ConfigurationCaisse() {
  const { peut } = usePermissions();
  return (
    <div className="flex flex-col gap-8">
      <Modes modifiable={peut("fee.manage")} />
      <Caisses modifiable={peut("fee.manage")} />
      {peut("expense.read") ? (
        <Categories modifiable={peut("expense.manage")} />
      ) : null}
    </div>
  );
}

type LibellesEtat = { actif: string; inactif: string };

/** Liste courte réglée par l'école : on ajoute, on renomme, on désactive. */
export function Referentiel<T extends { id: string; name: string; active: boolean }>({
  titre,
  aide,
  chemin,
  ajouter,
  vide,
  modifiable,
  etats,
  colonnes,
  formulaire,
}: {
  titre: string;
  aide: string;
  chemin: string;
  ajouter: string;
  vide: string;
  modifiable: boolean;
  etats: LibellesEtat;
  colonnes: Colonne<T>[];
  formulaire: (element: T | null, surFin: () => void) => React.ReactNode;
}) {
  const lecture = useLecture<{ items: T[] }>(chemin);
  const [edition, setEdition] = React.useState<Edition<T>>(null);
  const fermer = () => setEdition(null);
  return (
    <SectionPage
      titre={titre}
      aide={aide}
      actions={
        modifiable ? (
          <Button variant="secondary" onClick={() => setEdition("nouveau")}>
            <Plus aria-hidden="true" className="size-4.5" />
            {ajouter}
          </Button>
        ) : null
      }
    >
      <EtatLecture
        lecture={lecture}
        estVide={({ items }) => items.length === 0}
        vide={<p className="text-small text-texte-2">{vide}</p>}
      >
        {({ items }) => (
          <Tableau
            legende={titre}
            lignes={items}
            cle={(ligne) => ligne.id}
            colonnes={[
              { cle: "name", titre: "Nom", rendu: (ligne) => ligne.name },
              ...colonnes,
              {
                cle: "active",
                titre: "État",
                mobile: "valeur",
                rendu: (ligne) =>
                  ligne.active ? (
                    <Statut>{etats.actif}</Statut>
                  ) : (
                    <Statut ton="neutral" icone={Ban}>
                      {etats.inactif}
                    </Statut>
                  ),
              },
            ]}
            actions={
              modifiable
                ? (ligne) => (
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={`Modifier ${ligne.name}`}
                      onClick={() => setEdition(ligne)}
                    >
                      Modifier
                    </Button>
                  )
                : undefined
            }
          />
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {edition !== null ? (
          <SheetContent
            titre={edition === "nouveau" ? ajouter : `Modifier « ${edition.name} »`}
          >
            {formulaire(edition === "nouveau" ? null : edition, fermer)}
          </SheetContent>
        ) : null}
      </Sheet>
    </SectionPage>
  );
}

function Modes({ modifiable }: { modifiable: boolean }) {
  return (
    <Referentiel<ModePaiement>
      titre="Modes de paiement"
      aide="Seuls les modes actifs sont proposés au guichet."
      chemin="/finance/payment-methods"
      ajouter="Ajouter un mode"
      vide="Aucun mode de paiement : l'encaissement n'est pas encore possible."
      modifiable={modifiable}
      etats={{ actif: "Actif", inactif: "Désactivé" }}
      colonnes={[
        { cle: "kind", titre: "Type", rendu: (m) => GENRES_MODE[m.kind] },
        {
          cle: "reference",
          titre: "Référence",
          mobile: "precision",
          rendu: (m) => (m.requires_reference ? "Obligatoire" : "Facultative"),
        },
      ]}
      formulaire={(mode, surFin) => <FormulaireMode mode={mode} surFin={surFin} />}
    />
  );
}

const schemaMode = z.object({
  name: texteRequis("Indiquez le nom du mode de paiement.", 60),
  kind: choixRequis("Choisissez un type."),
  requires_reference: z.boolean(),
  active: z.boolean(),
});

function FormulaireMode({
  mode,
  surFin,
}: {
  mode: ModePaiement | null;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaMode,
    valeurs: {
      name: mode?.name ?? "",
      kind: mode?.kind ?? "",
      requires_reference: mode?.requires_reference ?? false,
      active: mode?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaMode>, ModePaiement>({
    methode: mode ? "PUT" : "POST",
    chemin: mode ? `/finance/payment-methods/${mode.id}` : "/finance/payment-methods",
    corps: (saisie) => (mode ? { ...saisie, version: mode.version } : saisie),
    invalide: ["/finance"],
    succes: "Mode de paiement enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte nom="name" libelle="Nom" maxLength={60} />
      <ChampChoix
        nom="kind"
        libelle="Type"
        desactive={mode?.used}
        aide={
          mode?.used
            ? "Ce mode a déjà servi : son type ne change plus."
            : "Les espèces s'encaissent dans une caisse ouverte."
        }
        options={(Object.keys(GENRES_MODE) as GenreMode[]).map((genre) => ({
          valeur: genre,
          libelle: GENRES_MODE[genre],
        }))}
      />
      <ChampInterrupteur
        nom="requires_reference"
        libelle="Référence obligatoire"
        aide="Numéro de virement ou de transaction, demandé à chaque paiement."
      />
      <ChampInterrupteur nom="active" libelle="Proposé au guichet" />
      <ActionsFormulaire libelle="Enregistrer le mode" surAnnulation={surFin} />
    </Formulaire>
  );
}

type Campus = { id: string; name: string; active: boolean };

function useCampus(): readonly Campus[] {
  const { peut } = usePermissions();
  const lecture = useLecture<{ items: Campus[] }>(
    peut("tenant.settings.read") ? "/school/campuses" : null,
    { fraicheur: 5 * 60_000 },
  );
  return lecture.data?.items ?? [];
}

function Caisses({ modifiable }: { modifiable: boolean }) {
  const plusieursCampus =
    useCampus().filter(({ active }) => active).length > 1;
  return (
    <Referentiel<Caisse>
      titre="Caisses"
      aide="Une caisse tient une seule devise. Créez-en une pour les USD et une pour les CDF."
      chemin="/finance/cash-registers"
      ajouter="Ajouter une caisse"
      vide="Aucune caisse : les espèces ne peuvent pas encore être encaissées."
      modifiable={modifiable}
      etats={{ actif: "En service", inactif: "Hors service" }}
      colonnes={[
        { cle: "currency", titre: "Devise", rendu: (c) => c.currency },
        ...(plusieursCampus
          ? [
              {
                cle: "campus",
                titre: "Campus",
                mobile: "precision" as const,
                rendu: (c: Caisse) => c.campus?.name ?? "Toute l'école",
              },
            ]
          : []),
        {
          cle: "cashiers",
          titre: "Caissiers",
          mobile: "precision",
          rendu: (c) =>
            c.cashiers.length === 0
              ? "Tous les caissiers"
              : nomsCaissiers(c.cashiers),
        },
        {
          cle: "session",
          titre: "Aujourd'hui",
          rendu: (c) => (c.open_session ? "Ouverte" : "Fermée"),
        },
      ]}
      formulaire={(caisse, surFin) => (
        <FormulaireCaisse caisse={caisse} surFin={surFin} />
      )}
    />
  );
}

const CAISSIERS = [
  { valeur: "tous", libelle: "Tous" },
  { valeur: "certains", libelle: "Certains" },
];

const schemaCaisse = z
  .object({
    name: texteRequis("Indiquez le nom de la caisse.", 60),
    currency: choixRequis("Choisissez une devise."),
    campus_id: choixOptionnel(),
    caissiers: z.enum(["tous", "certains"]),
    cashier_ids: z.array(z.string()),
    active: z.boolean(),
  })
  .refine((s) => s.caissiers === "tous" || s.cashier_ids.length > 0, {
    path: ["cashier_ids"],
    message: "Choisissez au moins une personne.",
  });

function FormulaireCaisse({
  caisse,
  surFin,
}: {
  caisse: Caisse | null;
  surFin: () => void;
}) {
  const actuels = caisse?.cashiers ?? [];
  const campus = useCampus().filter(
    ({ id, active }) => active || id === caisse?.campus?.id,
  );
  const formulaire = useFormulaire({
    schema: schemaCaisse,
    valeurs: {
      name: caisse?.name ?? "",
      currency: caisse?.currency ?? "",
      campus_id: caisse?.campus?.id ?? "",
      caissiers: actuels.length > 0 ? "certains" : "tous",
      cashier_ids: actuels.map(({ user_id }) => user_id),
      active: caisse?.active ?? true,
    },
  });
  const reservee =
    useWatch({ control: formulaire.control, name: "caissiers" }) === "certains";
  const enregistrer = useEcriture<z.output<typeof schemaCaisse>, Caisse>({
    methode: caisse ? "PUT" : "POST",
    chemin: caisse ? `/finance/cash-registers/${caisse.id}` : "/finance/cash-registers",
    corps: ({ caissiers, cashier_ids, ...saisie }) => {
      const choisis = caissiers === "tous" ? [] : cashier_ids;
      const inchanges =
        choisis.length === actuels.length &&
        actuels.every(({ user_id }) => choisis.includes(user_id));
      return {
        ...saisie,
        // Une liste inchangée ne part pas : l'API y refuserait un caissier qui
        // n'encaisse plus, et la caisse ne pourrait plus être mise hors service.
        ...(!inchanges && { cashier_ids: choisis }),
        ...(caisse && { version: caisse.version }),
      };
    },
    invalide: ["/finance"],
    succes: "Caisse enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte nom="name" libelle="Nom" maxLength={60} />
      <ChampSegmente
        nom="currency"
        libelle="Devise"
        segments={DEVISES}
        desactive={caisse?.used}
        aide={
          caisse?.used
            ? "Cette caisse a déjà servi : sa devise ne change plus."
            : undefined
        }
      />
      {/* Une école sur un seul site n'a rien à choisir. */}
      {campus.length > 1 ? (
        <ChampChoix
          nom="campus_id"
          libelle="Campus"
          facultatif
          optionVide="Toute l'école"
          invite="Toute l'école"
          options={campus.map(({ id, name }) => ({ valeur: id, libelle: name }))}
        />
      ) : null}
      <ChampSegmente
        nom="caissiers"
        libelle="Caissiers"
        segments={CAISSIERS}
        aide={
          reservee
            ? "Seules les personnes choisies peuvent ouvrir cette caisse."
            : "Toute personne qui encaisse peut ouvrir cette caisse."
        }
      />
      {reservee ? <ChoixCaissiers actuels={actuels} /> : null}
      <ChampInterrupteur nom="active" libelle="Caisse en service" />
      <ActionsFormulaire libelle="Enregistrer la caisse" surAnnulation={surFin} />
    </Formulaire>
  );
}

/** Personnes qui encaissent, à cocher par leur nom. */
function ChoixCaissiers({ actuels }: { actuels: readonly Caissier[] }) {
  const lecture = useLecture<{ items: Caissier[] }>(
    "/finance/cash-registers/cashiers",
  );
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les personnes qui encaissent n'ont pas pu être chargées."
      chargement={
        <SkeletonTable rows={2} columns={1} label="Chargement des personnes…" />
      }
    >
      {({ items }) => {
        // Un caissier qui a perdu ce droit reste coché : le retirer sans le dire
        // pourrait vider la liste, donc ouvrir la caisse à tous.
        const partis = actuels.filter(
          ({ user_id }) => !items.some((personne) => personne.user_id === user_id),
        );
        return (
          <Champ nom="cashier_ids" libelle="Personnes" groupe>
            {({ id, value, onChange, ...controle }) => {
              const choisies = value as unknown as string[];
              return (
                <div
                  id={id}
                  role="group"
                  aria-label="Personnes"
                  aria-describedby={controle["aria-describedby"]}
                  className="flex flex-col"
                >
                  {[...items, ...partis].map((personne) => (
                    <label
                      key={personne.user_id}
                      className="flex min-h-11 cursor-pointer items-center gap-3 text-small md:min-h-9 pointer-coarse:min-h-11"
                    >
                      <Checkbox
                        checked={choisies.includes(personne.user_id)}
                        aria-invalid={controle["aria-invalid"]}
                        onCheckedChange={(cochee) =>
                          onChange(
                            cochee === true
                              ? [...choisies, personne.user_id]
                              : choisies.filter((c) => c !== personne.user_id),
                          )
                        }
                      />
                      <span className="min-w-0 break-words">
                        {personne.label}
                        {partis.includes(personne) ? " · n'encaisse plus" : null}
                      </span>
                    </label>
                  ))}
                </div>
              );
            }}
          </Champ>
        );
      }}
    </EtatLecture>
  );
}

function Categories({ modifiable }: { modifiable: boolean }) {
  return (
    <Referentiel<CategorieDepense>
      titre="Catégories de dépenses"
      aide="Elles classent les sorties d'argent de l'école."
      chemin="/finance/expense-categories"
      ajouter="Ajouter une catégorie"
      vide="Aucune catégorie : créez-en une avant de saisir une dépense."
      modifiable={modifiable}
      etats={{ actif: "Active", inactif: "Désactivée" }}
      colonnes={[]}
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
  categorie: CategorieDepense | null;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaCategorie,
    valeurs: { name: categorie?.name ?? "", active: categorie?.active ?? true },
  });
  const enregistrer = useEcriture<z.output<typeof schemaCategorie>, CategorieDepense>({
    methode: categorie ? "PUT" : "POST",
    chemin: categorie
      ? `/finance/expense-categories/${categorie.id}`
      : "/finance/expense-categories",
    corps: (saisie) => ({ ...saisie, version: categorie?.version }),
    invalide: ["/finance/expense-categories"],
    succes: "Catégorie enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampTexte nom="name" libelle="Nom" maxLength={80} />
      <ChampInterrupteur nom="active" libelle="Proposée à la saisie" />
      <ActionsFormulaire
        libelle="Enregistrer la catégorie"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
