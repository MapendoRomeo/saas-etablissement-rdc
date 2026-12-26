"use client";

/**
 * Calendrier d'une année : ses dates et celles de toutes ses périodes, dans un
 * seul formulaire et un seul envoi. L'API contrôle l'état final, donc deux
 * périodes voisines se déplacent ensemble. Les champs portent les mêmes noms
 * que l'API (`periods.0.periods.1.start_date`) : ses refus tombent sous le bon
 * champ.
 */

import * as React from "react";
import { useFieldArray, useFormContext, useWatch } from "react-hook-form";
import { z } from "zod";
import { Plus, X } from "lucide-react";
import {
  ActionsFormulaire,
  ChampDate,
  ChampTexte,
  Formulaire,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import {
  BarreActions,
  useAvertissementSortie,
} from "@/components/patterns/barre-actions";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import {
  DECOUPAGES,
  decoupageDe,
  type Decoupage,
} from "@/features/tenant/libelles";
import type {
  Annee,
  ModeleAnnee,
  PeriodeProposee,
  TypePeriode,
} from "@/features/tenant/types";
import { useLecture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

type Bornes = { start_date: string; end_date: string };

const ORDRE = {
  path: ["end_date"],
  message: "La date de fin doit suivre la date de début.",
};
const dansLOrdre = ({ start_date, end_date }: Bornes) => start_date < end_date;

const champsPeriode = {
  /** Absent pour une période à créer. */
  id: z.string().optional(),
  version: z.number().optional(),
  period_type: z.string(),
  name: texteRequis("Donnez un nom à la période.", 80),
  start_date: dateRequise("Indiquez le premier jour."),
  end_date: dateRequise("Indiquez le dernier jour."),
};

const schemaCalendrier = z
  .object({
    name: texteRequis("Nommez l'année, par exemple 2026-2027.", 40),
    start_date: dateRequise("Indiquez le premier jour."),
    end_date: dateRequise("Indiquez le dernier jour."),
    periods: z.array(
      z
        .object({
          ...champsPeriode,
          periods: z.array(z.object(champsPeriode).refine(dansLOrdre, ORDRE)),
        })
        .refine(dansLOrdre, ORDRE),
    ),
  })
  .refine(dansLOrdre, ORDRE);

export type SaisieCalendrier = z.output<typeof schemaCalendrier>;
type SaisiePeriode = Omit<SaisieCalendrier["periods"][number], "periods">;

/** Valeurs du formulaire à partir d'une année enregistrée. */
export function depuisAnnee(annee: Annee): SaisieCalendrier {
  const champs = (periode: Annee["periods"][number]): SaisiePeriode => ({
    id: periode.id,
    version: periode.version,
    period_type: periode.period_type,
    name: periode.name,
    start_date: periode.start_date,
    end_date: periode.end_date,
  });
  return {
    name: annee.name,
    start_date: annee.start_date,
    end_date: annee.end_date,
    periods: annee.periods
      .filter((periode) => periode.parent_period_id === null)
      .map((racine) => ({
        ...champs(racine),
        periods: annee.periods
          .filter((periode) => periode.parent_period_id === racine.id)
          .map(champs),
      })),
  };
}

function depuisProposition(periodes: readonly PeriodeProposee[]) {
  const champs = (periode: PeriodeProposee) => ({
    period_type: periode.period_type,
    name: periode.name,
    start_date: periode.start_date,
    end_date: periode.end_date,
  });
  return periodes.map((racine) => ({
    ...champs(racine),
    periods: (racine.periods ?? []).map(champs),
  }));
}

/** Valeurs du formulaire à partir du modèle proposé par l'API. */
export function depuisModele(modele: ModeleAnnee): SaisieCalendrier {
  return { ...modele, periods: depuisProposition(modele.periods) };
}

export type FormulaireCalendrierProps = {
  valeurs: SaisieCalendrier;
  libelle: string;
  surEnvoi: (saisie: SaisieCalendrier) => Promise<unknown>;
  surAnnulation: () => void;
};

export function FormulaireCalendrier({
  valeurs,
  libelle,
  surEnvoi,
  surAnnulation,
}: FormulaireCalendrierProps) {
  const formulaire = useFormulaire({ schema: schemaCalendrier, valeurs });
  const [enregistre, setEnregistre] = React.useState(false);
  useAvertissementSortie(formulaire.formState.isDirty && !enregistre);
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        await surEnvoi(saisie);
        setEnregistre(true);
      }}
      className="gap-8"
    >
      <SectionPage titre="Année" className="gap-4">
        <ChampTexte
          nom="name"
          libelle="Nom de l'année"
          className="md:max-w-60"
          maxLength={40}
        />
        <Dates prefixe="" />
      </SectionPage>
      <Periodes />
      <BarreActions>
        <ActionsFormulaire
          libelle={libelle}
          desactive={enregistre}
          surAnnulation={surAnnulation}
        />
      </BarreActions>
    </Formulaire>
  );
}

function Dates({ prefixe }: { prefixe: string }) {
  return (
    <div className="grid grid-cols-2 gap-4 md:max-w-90">
      <ChampDate nom={`${prefixe}start_date`} libelle="Premier jour" />
      <ChampDate nom={`${prefixe}end_date`} libelle="Dernier jour" />
    </div>
  );
}

const DATE_COMPLETE = /^(19|20)\d{2}-\d{2}-\d{2}$/;

const SEGMENTS = Object.entries(DECOUPAGES).map(([valeur, { choix }]) => ({
  valeur,
  libelle: choix,
}));

const partieVide = (type: Decoupage) => ({
  period_type: type,
  name: "",
  start_date: "",
  end_date: "",
  periods: [],
});

function Periodes() {
  const { control, getValues, setValue } = useFormContext<SaisieCalendrier>();
  const { fields, append, remove, replace } = useFieldArray({
    control,
    name: "periods",
    keyName: "cle",
  });
  const [debut, fin] = useWatch({ control, name: ["start_date", "end_date"] });
  // Une année déjà découpée garde ses périodes : le modèle ne remplace que
  // des périodes qui ne sont pas encore enregistrées.
  const nouvelles = fields.every((periode) => !periode.id);
  const datesValides =
    DATE_COMPLETE.test(debut) && DATE_COMPLETE.test(fin) && debut < fin;
  const [decoupage, setDecoupage] = React.useState(() =>
    decoupageDe(getValues("periods").map((p) => p.period_type as TypePeriode)),
  );
  const mots = DECOUPAGES[decoupage];
  const modele = useLecture<ModeleAnnee>(
    nouvelles && datesValides && mots.proposer
      ? "/academics/years/template"
      : null,
    {
      parametres: { start_date: debut, end_date: fin, division: decoupage },
      fraicheur: Infinity,
    },
  );

  // Les périodes proposées suivent les dates de l'année tant que personne ne
  // les a retouchées.
  const proposees = React.useRef(JSON.stringify(getValues("periods")));
  const appliquer = React.useCallback(
    (proposition: ModeleAnnee) => {
      const periodes = depuisProposition(proposition.periods);
      proposees.current = JSON.stringify(periodes);
      replace(periodes);
    },
    [replace],
  );
  React.useEffect(() => {
    if (!modele.data || !nouvelles) return;
    const actuelles = getValues("periods");
    const intactes =
      actuelles.length > 0 && JSON.stringify(actuelles) === proposees.current;
    if (intactes) appliquer(modele.data);
  }, [modele.data, nouvelles, getValues, appliquer]);

  function changerDecoupage(choix: string) {
    const suivant = choix as Decoupage;
    setDecoupage(suivant);
    if (!nouvelles) {
      // Déjà enregistrées, les parties gardent leurs noms et leurs dates.
      fields.forEach((_, rang) =>
        setValue(`periods.${rang}.period_type`, suivant, { shouldDirty: true }),
      );
    } else {
      // Rien ne reste de l'ancien découpage, même si aucune proposition n'arrive. Elle
      // remplit la partie vide, jamais ce que l'école y a déjà écrit.
      const vide = [partieVide(suivant)];
      proposees.current = JSON.stringify(vide);
      replace(vide);
    }
  }

  return (
    <SectionPage
      titre="Périodes"
      aide={
        nouvelles && fields.length > 0 && mots.proposer && !modele.error
          ? "Dates calculées d'après celles de l'année. Ajustez-les selon votre calendrier."
          : mots.aide
      }
      actions={
        nouvelles && modele.data ? (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              if (modele.data) appliquer(modele.data);
            }}
          >
            {fields.length > 0
              ? "Recalculer les dates"
              : mots.proposer}
          </Button>
        ) : null
      }
      className="gap-6"
    >
      <ChoixSegmente
        libelle="Découpage de l'année"
        segments={SEGMENTS}
        valeur={decoupage}
        surChangement={changerDecoupage}
        className="self-start"
      />
      {modele.error ? (
        <Alerte
          ton="attention"
          titre={modele.error.message}
          action={
            modele.error.statut === 422 ? undefined : (
              <Button
                variant="secondary"
                loading={modele.isFetching}
                loadingText="Calcul…"
                onClick={() => void modele.refetch()}
              >
                Réessayer
              </Button>
            )
          }
        >
          Aucune date n&apos;est proposée pour les périodes : indiquez-les
          vous-même.
        </Alerte>
      ) : null}
      {fields.map((partie, rang) => (
        <Partie
          key={partie.cle}
          rang={rang}
          libelle={mots.nom}
          surRetrait={partie.id ? undefined : () => remove(rang)}
        />
      ))}
      <div>
        <Button
          variant="secondary"
          onClick={() => append(partieVide(decoupage))}
        >
          <Plus aria-hidden="true" className="size-4.5" />
          {mots.ajouter}
        </Button>
      </div>
    </SectionPage>
  );
}

/** Un semestre, un trimestre ou une partie que l'école nomme, et ses périodes. */
function Partie({
  rang,
  libelle,
  surRetrait,
}: {
  rang: number;
  libelle: string;
  surRetrait?: () => void;
}) {
  const { control } = useFormContext<SaisieCalendrier>();
  const { fields, append, remove } = useFieldArray({
    control,
    name: `periods.${rang}.periods`,
    keyName: "cle",
  });
  const nom = useWatch({ control, name: `periods.${rang}.name` });
  const prefixe = `periods.${rang}.`;
  const appellation =
    nom || `${libelle === "Nom" ? "Partie" : libelle} ${rang + 1}`;
  return (
    <fieldset className="flex flex-col gap-4 border-t border-separateur pt-5">
      <legend className="sr-only">{appellation}</legend>
      <LignePeriode
        prefixe={prefixe}
        libelle={libelle}
        appellation={appellation}
        surRetrait={surRetrait}
      />
      <div className="flex flex-col gap-4 md:pl-6">
        {fields.map((periode, index) => (
          <div
            key={periode.cle}
            role="group"
            aria-label={periode.name || `Période ${index + 1}`}
          >
            <LignePeriode
              prefixe={`${prefixe}periods.${index}.`}
              libelle="Période"
              appellation={periode.name || `Période ${index + 1}`}
              surRetrait={periode.id ? undefined : () => remove(index)}
            />
          </div>
        ))}
        <div>
          <Button
            variant="ghost"
            size="sm"
            aria-label={`Ajouter une période dans « ${appellation} »`}
            onClick={() =>
              append({
                period_type: "term",
                name: "",
                start_date: "",
                end_date: "",
              })
            }
          >
            <Plus aria-hidden="true" className="size-4" />
            Ajouter une période
          </Button>
        </div>
      </div>
    </fieldset>
  );
}

function LignePeriode({
  prefixe,
  libelle,
  appellation,
  surRetrait,
}: {
  prefixe: string;
  libelle: string;
  appellation: string;
  surRetrait?: () => void;
}) {
  return (
    <div
      className={cn(
        "grid grid-cols-2 items-start gap-x-3 gap-y-3",
        "md:grid-cols-[minmax(0,1fr)_9.5rem_9.5rem_2.25rem]",
      )}
    >
      <ChampTexte
        nom={`${prefixe}name`}
        libelle={libelle}
        className="col-span-2 md:col-span-1"
        maxLength={80}
      />
      <ChampDate nom={`${prefixe}start_date`} libelle="Premier jour" />
      <ChampDate nom={`${prefixe}end_date`} libelle="Dernier jour" />
      {surRetrait ? (
        <Button
          variant="ghost"
          size="icone"
          aria-label={`Retirer « ${appellation} »`}
          onClick={surRetrait}
          className="col-span-2 justify-self-start text-texte-2 md:col-span-1 md:mt-6.5"
        >
          <X aria-hidden="true" className="size-4.5" />
        </Button>
      ) : null}
    </div>
  );
}
