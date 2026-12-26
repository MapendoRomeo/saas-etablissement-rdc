"use client";

/** Offres de la plateforme (UX-PLT-05) : liste et saisie en feuille latérale. */

import * as React from "react";
import { Eye, EyeOff, Pencil, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampMontant,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  entierRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { ChoixModules } from "@/features/abonnements/choix-modules";
import { EchecEcriture } from "@/features/abonnements/echec-ecriture";
import {
  RYTHMES,
  formatPrix,
  pluriel,
  type ModuleCatalogue,
  type Offre,
  type OffresEtModules,
} from "@/features/abonnements/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { enSaisie, enUniteMineure, type Currency } from "@/lib/format";

const CHEMIN = "/platform/plans";

const plafond = z
  .string()
  .trim()
  .refine(
    (v) => v === "" || (/^\d{1,7}$/.test(v) && Number(v) > 0),
    "Indiquez un nombre d'élèves, ou laissez vide.",
  )
  .transform((v) => (v === "" ? null : Number(v)));

const jours = (max: number) =>
  entierRequis(`Indiquez un nombre de jours, de 0 à ${max}.`, 0, max);

const schemaOffre = z
  .object({
    name: texteRequis("Donnez un nom à l'offre.", 100),
    code: z
      .string()
      .trim()
      .regex(
        /^[A-Za-z0-9][A-Za-z0-9_-]{1,31}$/,
        "2 à 32 lettres sans accent, chiffres ou tirets.",
      ),
    description: texteOptionnel(500),
    billing_interval: choixRequis("Choisissez le rythme de facturation."),
    currency: z.string(),
    price: z.string(),
    max_students: plafond,
    modules: z.array(z.string()),
    trial_days: jours(365),
    payment_terms_days: jours(180),
    grace_days: jours(180),
    reminder_days: jours(90),
  })
  .refine(
    ({ price, currency }) =>
      enUniteMineure(price, currency as Currency) !== null,
    {
      path: ["price"],
      message: "Indiquez un prix valide ; les francs n'ont pas de centimes.",
    },
  );

function FormulaireOffre({
  offre,
  catalogue,
  delais,
  surFin,
}: {
  offre: Offre | null;
  catalogue: readonly ModuleCatalogue[];
  /** Proposés pour une offre nouvelle, depuis les paramètres de la plateforme. */
  delais: OffresEtModules["defaults"];
  surFin: () => void;
}) {
  // Un abonnement se facture en dollars (FR-SBS-003). Une offre d'avant cette règle
  // garde sa devise.
  const devise = offre?.currency ?? "USD";
  const formulaire = useFormulaire({
    schema: schemaOffre,
    valeurs: {
      name: offre?.name ?? "",
      code: offre?.code ?? "",
      description: offre?.description ?? "",
      billing_interval: offre?.billing_interval ?? "",
      currency: devise,
      price: offre ? enSaisie(offre.price_minor, offre.currency) : "",
      max_students: offre?.max_students?.toString() ?? "",
      modules: offre?.modules ?? [],
      trial_days: String(offre?.trial_days ?? delais.trial_days),
      payment_terms_days: offre?.payment_terms_days.toString() ?? "",
      grace_days: String(offre?.grace_days ?? delais.grace_days),
      reminder_days: offre?.reminder_days.toString() ?? "",
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaOffre>, Offre>({
    methode: offre ? "PUT" : "POST",
    chemin: offre ? `${CHEMIN}/${offre.id}` : CHEMIN,
    corps: ({ price, ...saisie }) => ({
      ...saisie,
      price_minor: enUniteMineure(price, saisie.currency as Currency),
      active: offre?.active ?? true,
      version: offre?.version,
    }),
    invalide: [CHEMIN],
    succes: "Offre enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ price_minor: "price" }}
    >
      <RangeeChamps>
        <ChampTexte nom="name" libelle="Nom" maxLength={100} />
        <ChampTexte nom="code" libelle="Code" maxLength={32} />
      </RangeeChamps>
      <ChampZoneTexte
        nom="description"
        libelle="Description"
        lignes={2}
        facultatif
      />
      <ChampSegmente
        nom="billing_interval"
        libelle="Facturation"
        segments={Object.entries(RYTHMES).map(([valeur, { libelle }]) => ({
          valeur,
          libelle,
        }))}
      />
      <ChampMontant
        nom="price"
        libelle="Prix par période"
        devise={devise}
        aide="0 pour une offre gratuite. L'école peut régler en francs, au taux du jour."
      />
      <ChampTexte
        nom="max_students"
        libelle="Plafond d'élèves"
        inputMode="numeric"
        aide="Laissez vide pour ne pas limiter."
        facultatif
      />
      <Champ nom="modules" libelle="Modules inclus">
        {({ value, onChange }) => (
          <ChoixModules
            catalogue={catalogue}
            choisis={value as unknown as string[]}
            surChangement={onChange}
          />
        )}
      </Champ>
      <RangeeChamps>
        <ChampTexte
          nom="trial_days"
          libelle="Essai, en jours"
          inputMode="numeric"
          aide="0 si l'offre n'a pas d'essai."
        />
        <ChampTexte
          nom="payment_terms_days"
          libelle="Délai de paiement, en jours"
          inputMode="numeric"
          aide="Après l'émission de la facture."
        />
        <ChampTexte
          nom="grace_days"
          libelle="Délai de grâce, en jours"
          inputMode="numeric"
          aide="Entre le constat du retard et la suspension."
        />
        <ChampTexte
          nom="reminder_days"
          libelle="Rappel, en jours"
          inputMode="numeric"
          aide="Avant la fin de chaque période."
        />
      </RangeeChamps>
      <ActionsFormulaire
        libelle="Enregistrer l'offre"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function EcranOffres() {
  const lecture = useLecture<OffresEtModules>(CHEMIN);
  const [edition, setEdition] = React.useState<Offre | "nouvelle" | null>(null);
  const basculer = useEcriture<Offre, Offre>({
    methode: "PUT",
    chemin: (offre) => `${CHEMIN}/${offre.id}`,
    corps: (offre) => ({ ...offre, active: !offre.active }),
    invalide: [CHEMIN],
    succes: (offre) =>
      offre.active ? "Offre proposée de nouveau." : "Offre retirée.",
  });
  const creer = (
    <Button onClick={() => setEdition("nouvelle")}>
      <Plus aria-hidden="true" className="size-4.5" />
      Créer une offre
    </Button>
  );
  const vide = lecture.data?.items.length === 0;
  return (
    <CorpsPage>
      <EntetePage
        titre="Offres"
        contexte="Une modification ne change pas les abonnements déjà souscrits."
        actions={lecture.data && !vide ? creer : null}
      />
      <EchecEcriture erreur={basculer.error} />
      <EtatLecture
        lecture={lecture}
        titreErreur="Les offres n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucune offre n'est encore définie."
            description="Une offre fixe le prix, les modules et les délais d'un abonnement."
            action={creer}
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Offres de la plateforme"
            lignes={items}
            cle={(offre) => offre.id}
            colonnes={[
              {
                cle: "name",
                titre: "Offre",
                rendu: (offre) => (
                  <span className="font-semibold text-texte-1">{offre.name}</span>
                ),
              },
              {
                cle: "price",
                titre: "Prix",
                alignement: "droite",
                mobile: "valeur",
                rendu: formatPrix,
              },
              {
                cle: "max_students",
                titre: "Plafond d'élèves",
                alignement: "droite",
                rendu: (offre) => offre.max_students ?? "Aucun",
                mobile: "masquee",
              },
              {
                cle: "modules",
                titre: "Modules",
                rendu: (offre) =>
                  pluriel(offre.modules.length, "module", "modules"),
              },
              {
                cle: "subscriber_count",
                titre: "Abonnés",
                alignement: "droite",
                secondaire: true,
                rendu: (offre) => offre.subscriber_count,
                mobile: "masquee",
              },
              {
                cle: "active",
                titre: "Statut",
                rendu: (offre) => (
                  <Statut
                    ton={offre.active ? undefined : "neutral"}
                    icone={EyeOff}
                  >
                    {offre.active ? "Proposée" : "Retirée"}
                  </Statut>
                ),
              },
            ]}
            actions={(offre) => (
              <MenuActions
                libelle={`Actions pour ${offre.name}`}
                actions={[
                  {
                    libelle: "Modifier",
                    icone: Pencil,
                    surChoix: () => setEdition(offre),
                  },
                  offre.active
                    ? {
                        libelle: "Ne plus proposer",
                        icone: EyeOff,
                        surChoix: () => basculer.mutate(offre),
                      }
                    : {
                        libelle: "Proposer de nouveau",
                        icone: Eye,
                        surChoix: () => basculer.mutate(offre),
                      },
                ]}
              />
            )}
          />
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => !ouvert && setEdition(null)}
      >
        <SheetContent
          titre={
            edition === "nouvelle" ? "Créer une offre" : "Modifier l'offre"
          }
        >
          {edition && lecture.data ? (
            <FormulaireOffre
              offre={edition === "nouvelle" ? null : edition}
              catalogue={lecture.data.modules}
              delais={lecture.data.defaults}
              surFin={() => setEdition(null)}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
