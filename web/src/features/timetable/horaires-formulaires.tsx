"use client";

/** Saisie des horaires : un créneau, une journée composée, une recopie. */

import * as React from "react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  entierRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { DialogFooter } from "@/components/ui/dialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { appelApi } from "@/lib/api/client";
import { ErreurApi, useEcriture } from "@/lib/api/requetes";
import { ChoixJours } from "./choix-jours";
import {
  ConflitsAConfirmer,
  useConflitsAConfirmer,
} from "./conflits-a-confirmer";
import {
  JOURS,
  composerJournee,
  formatPlage,
  nomJour,
  type ModeleJournee,
} from "./semaine";
import type { Creneau, ListeCreneaux } from "./types";

const LECTURES = ["/timetable"];

const heureRequise = (message: string) =>
  z.string().regex(/^([01]\d|2[0-3]):[0-5]\d$/, message);

const schemaCreneau = z
  .object({
    day_of_week: choixRequis("Choisissez un jour."),
    label: texteRequis("Indiquez un libellé, par exemple « 1re heure ».", 60),
    start_time: heureRequise("Indiquez l'heure de début."),
    end_time: heureRequise("Indiquez l'heure de fin."),
  })
  .refine((v) => v.start_time < v.end_time, {
    path: ["end_time"],
    message: "La fin doit suivre le début.",
  });

export function FormulaireCreneau({
  creneau,
  niveau,
  jour,
  surFin,
}: {
  creneau: Creneau | null;
  /** `null` : horaire commun à l'établissement. */
  niveau: string | null;
  jour: number;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaCreneau,
    valeurs: {
      day_of_week: String(creneau?.day_of_week ?? jour),
      label: creneau?.label ?? "",
      start_time: creneau?.start_time ?? "",
      end_time: creneau?.end_time ?? "",
    },
  });
  const conflits = useConflitsAConfirmer(
    useWatch({
      control: formulaire.control,
      name: ["day_of_week", "start_time", "end_time"],
    }).join(" "),
  );
  const enregistrer = useEcriture<z.output<typeof schemaCreneau>, Creneau>({
    methode: creneau ? "PUT" : "POST",
    chemin: creneau ? `/timetable/slots/${creneau.id}` : "/timetable/slots",
    corps: (saisie) => ({
      ...saisie,
      day_of_week: Number(saisie.day_of_week),
      education_level_id: niveau,
      ...(creneau ? { version: creneau.version, active: true } : {}),
      confirm_conflicts: conflits.confirme || undefined,
    }),
    invalide: LECTURES,
    succes: "Créneau enregistré.",
    apresSucces: surFin,
  });
  // Un créneau cité par un emploi du temps ou un appel garde ses heures : il
  // sort de l'horaire au lieu d'être supprimé.
  const cite = creneau?.used === true;
  const retirer = useEcriture<Creneau, unknown>({
    methode: cite ? "PUT" : "DELETE",
    chemin: ({ id }) => `/timetable/slots/${id}`,
    corps: (c) =>
      cite
        ? {
            education_level_id: c.education_level_id,
            day_of_week: c.day_of_week,
            start_time: c.start_time,
            end_time: c.end_time,
            label: c.label,
            version: c.version,
            active: false,
          }
        : undefined,
    invalide: LECTURES,
    succes: "Créneau retiré de l'horaire.",
    apresSucces: surFin,
  });
  return (
    <div className="flex flex-col gap-6">
      <Formulaire
        formulaire={formulaire}
        surEnvoi={(saisie) =>
          enregistrer.mutateAsync(saisie).catch(conflits.intercepter)
        }
      >
        <ChampChoix
          nom="day_of_week"
          libelle="Jour"
          options={JOURS.map(({ numero, nom }) => ({
            valeur: String(numero),
            libelle: nom,
          }))}
        />
        <ChampTexte
          nom="label"
          libelle="Libellé"
          placeholder="1re heure"
          maxLength={60}
        />
        <RangeeChamps className="sm:grid-cols-2">
          <ChampTexte nom="start_time" libelle="Début" type="time" />
          <ChampTexte nom="end_time" libelle="Fin" type="time" />
        </RangeeChamps>
        <ConflitsAConfirmer messages={conflits.messages} />
        <ActionsFormulaire
          libelle={
            conflits.confirme ? "Enregistrer quand même" : "Enregistrer le créneau"
          }
          surAnnulation={surFin}
        />
      </Formulaire>
      {creneau ? (
        <div className="flex flex-col items-start gap-2 border-t border-separateur pt-5">
          {retirer.error ? (
            <AlerteErreur
              titre={retirer.error.message}
              requestId={retirer.error.requestId}
            />
          ) : null}
          {creneau.planned ? (
            <p className="text-small text-texte-2">
              Des cours planifiés occupent ce créneau. S&apos;il est retiré, ils
              seront signalés à déplacer dans chaque emploi du temps.
            </p>
          ) : null}
          <Button
            variant="danger"
            loading={retirer.isPending}
            loadingText="Retrait…"
            onClick={() => retirer.mutate(creneau)}
          >
            Retirer de l&apos;horaire
          </Button>
        </div>
      ) : null}
    </div>
  );
}

/** Refus « ce jour a déjà des créneaux » : le remplacement se confirme. */
function Remplacement({
  erreur,
  accord,
  surAccord,
}: {
  erreur: ErreurApi | null;
  accord: boolean;
  surAccord: (accord: boolean) => void;
}) {
  const id = React.useId();
  if (!erreur) return null;
  if (erreur.code !== "DAY_NOT_EMPTY") {
    return <AlerteErreur titre={erreur.message} requestId={erreur.requestId} />;
  }
  return (
    <Alerte ton="attention" titre={erreur.message}>
      <span className="flex items-center gap-2">
        <Checkbox
          id={id}
          checked={accord}
          onCheckedChange={(coche) => surAccord(coche === true)}
        />
        <label htmlFor={id}>
          Remplacer les créneaux libres de ces jours
        </label>
      </span>
    </Alerte>
  );
}

const MODELE_INITIAL = {
  debut: "07:30",
  seances: "6",
  duree: "50",
  pauseApres: "3",
  dureePause: "20",
};

const schemaJournee = z.object({
  debut: heureRequise("Indiquez l'heure de la première séance."),
  seances: entierRequis("De 1 à 12 séances.", 1, 12),
  duree: entierRequis("De 10 à 240 minutes.", 10, 240),
  pauseApres: entierRequis("Indiquez un rang de séance, ou 0.", 0, 12),
  dureePause: entierRequis("De 0 à 180 minutes.", 0, 180),
});

function Apercu() {
  const valeurs = useWatch() as z.input<typeof schemaJournee>;
  const modele = schemaJournee.safeParse(valeurs);
  if (!modele.success) return null;
  const plages = composerJournee(modele.data satisfies ModeleJournee);
  return (
    <div className="flex flex-col gap-1.5">
      <p className="text-small font-medium">Aperçu</p>
      <ol
        aria-label="Aperçu de la journée"
        className="grid grid-cols-2 gap-x-6 gap-y-1 text-small tabular sm:grid-cols-3"
      >
        {plages.map((plage) => (
          <li key={plage.start_time}>
            <span className="text-texte-2">{plage.label}</span>{" "}
            {formatPlage(plage.start_time, plage.end_time)}
          </li>
        ))}
      </ol>
    </div>
  );
}

type SaisieJournee = { modele: ModeleJournee; jours: number[]; accord: boolean };

/** Compose le premier jour, puis le recopie : deux appels, un seul geste. */
async function enregistrerJournee(
  niveau: string | null,
  { modele, jours, accord }: SaisieJournee,
): Promise<ListeCreneaux> {
  const [premier, ...suivants] = jours;
  const journee = await appelApi<ListeCreneaux>("PUT", "/timetable/slots/day", {
    corps: {
      education_level_id: niveau,
      day_of_week: premier,
      slots: composerJournee(modele),
      replace: accord,
    },
  });
  if (!journee.ok) throw new ErreurApi(journee);
  if (suivants.length === 0) return journee.donnees;
  const copie = await appelApi<ListeCreneaux>(
    "POST",
    "/timetable/slots/duplicate",
    {
      corps: {
        education_level_id: niveau,
        day_of_week: premier,
        target_days: suivants,
        replace: accord,
      },
    },
  );
  if (!copie.ok) throw new ErreurApi(copie);
  return copie.donnees;
}

export function FormulaireJournee({
  niveau,
  surFin,
}: {
  niveau: string | null;
  surFin: (liste: ListeCreneaux) => void;
}) {
  const [jours, setJours] = React.useState<number[]>([1, 2, 3, 4, 5]);
  const [accord, setAccord] = React.useState(false);
  const [refus, setRefus] = React.useState<ErreurApi | null>(null);
  const idJours = React.useId();
  const formulaire = useFormulaire({
    schema: schemaJournee,
    valeurs: MODELE_INITIAL,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (modele) => {
        if (jours.length === 0) return;
        try {
          surFin(await enregistrerJournee(niveau, { modele, jours, accord }));
        } catch (erreur) {
          if (!(erreur instanceof ErreurApi)) throw erreur;
          setRefus(erreur);
        }
      }}
    >
      <FormField
        id={idJours}
        label="Jours concernés"
        group
        error={jours.length === 0 ? "Choisissez au moins un jour." : undefined}
      >
        {(controle) => (
          <ChoixJours
            {...controle}
            aria-label="Jours concernés"
            jours={jours}
            surChangement={setJours}
          />
        )}
      </FormField>
      <RangeeChamps className="md:grid-cols-3 lg:grid-cols-3">
        <ChampTexte nom="debut" libelle="Première séance à" type="time" />
        <ChampTexte
          nom="seances"
          libelle="Nombre de séances"
          inputMode="numeric"
        />
        <ChampTexte
          nom="duree"
          libelle="Durée (minutes)"
          inputMode="numeric"
        />
      </RangeeChamps>
      <RangeeChamps className="md:grid-cols-2">
        <ChampTexte
          nom="pauseApres"
          libelle="Récréation après la séance n°"
          aide="0 : pas de récréation."
          inputMode="numeric"
        />
        <ChampTexte
          nom="dureePause"
          libelle="Durée de la récréation (minutes)"
          inputMode="numeric"
        />
      </RangeeChamps>
      <Apercu />
      <Remplacement erreur={refus} accord={accord} surAccord={setAccord} />
      <ActionsFormulaire libelle="Enregistrer les horaires" />
    </Formulaire>
  );
}

/** Recopie d'une journée sur d'autres jours. */
export function FormulaireDuplication({
  niveau,
  jours,
  surFin,
}: {
  niveau: string | null;
  /** Jours qui ont des créneaux, donc recopiables. */
  jours: readonly number[];
  surFin: () => void;
}) {
  const [source, setSource] = React.useState(jours[0] ?? 1);
  const [cibles, setCibles] = React.useState<number[]>([]);
  const [accord, setAccord] = React.useState(false);
  const idSource = React.useId();
  const idCibles = React.useId();
  const retenues = cibles.filter((jour) => jour !== source);
  const dupliquer = useEcriture<void, ListeCreneaux>({
    chemin: "/timetable/slots/duplicate",
    corps: () => ({
      education_level_id: niveau,
      day_of_week: source,
      target_days: retenues,
      replace: accord,
    }),
    invalide: LECTURES,
    succes: `${nomJour(source)} recopié.`,
    apresSucces: surFin,
  });
  return (
    <form
      noValidate
      className="flex flex-col gap-5"
      onSubmit={(evenement) => {
        evenement.preventDefault();
        if (retenues.length > 0) dupliquer.mutate();
      }}
    >
      <FormField id={idSource} label="Journée à recopier">
        {(controle) => (
          <Select
            value={String(source)}
            onValueChange={(valeur) => setSource(Number(valeur))}
          >
            <SelectTrigger {...controle}>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {jours.map((jour) => (
                <SelectItem key={jour} value={String(jour)}>
                  {nomJour(jour)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      </FormField>
      <FormField id={idCibles} label="Vers" group>
        {(controle) => (
          <ChoixJours
            {...controle}
            aria-label="Jours de destination"
            jours={retenues}
            exclus={[source]}
            surChangement={setCibles}
          />
        )}
      </FormField>
      <Remplacement
        erreur={dupliquer.error}
        accord={accord}
        surAccord={setAccord}
      />
      <DialogFooter>
        <Button
          type="submit"
          loading={dupliquer.isPending}
          loadingText="Copie…"
          disabled={retenues.length === 0}
        >
          Recopier la journée
        </Button>
      </DialogFooter>
    </form>
  );
}

