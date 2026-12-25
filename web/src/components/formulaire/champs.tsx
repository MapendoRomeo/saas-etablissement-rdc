"use client";

/** Champs prêts à l'emploi, à placer dans un `Formulaire`. */

import * as React from "react";
import { useController, useFormContext } from "react-hook-form";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { useContexteFormulaire } from "@/components/formulaire/formulaire";
import {
  ChoixSegmente,
  type SegmentChoix,
} from "@/components/patterns/choix-segmente";
import { DateField } from "@/components/patterns/date-field";
import {
  FormField,
  type FieldControlProps,
} from "@/components/patterns/form-field";
import { GradeField } from "@/components/patterns/grade-field";
import { MoneyField } from "@/components/patterns/money-field";
import {
  SelecteurRecherche,
  type SelecteurRechercheProps,
} from "@/components/patterns/selecteur-recherche";
import type { Currency } from "@/lib/format";
import { cn } from "@/lib/utils";

export type ProprietesChamp = {
  /** Nom du champ dans le schéma ; de préférence celui du champ de l'API. */
  nom: string;
  libelle: string;
  aide?: React.ReactNode;
  /** Un champ est obligatoire sauf mention contraire. */
  facultatif?: boolean;
  desactive?: boolean;
  className?: string;
};

export type ControleChamp = FieldControlProps & {
  name: string;
  value: string;
  onChange: (valeur: unknown) => void;
  onBlur: () => void;
  ref: React.RefCallback<HTMLElement>;
  disabled?: boolean;
};

export type ChampProps = ProprietesChamp & {
  compteur?: React.ReactNode;
  /** Le contrôle est un groupe de boutons radio, qui porte son propre nom. */
  groupe?: boolean;
  children: (controle: ControleChamp) => React.ReactNode;
};

/**
 * Relie n'importe quel contrôle au formulaire.
 *
 * @example
 * <Champ nom="room_id" libelle="Salle">
 *   {({ onChange, ...controle }) => <MonControle {...controle} onChange={onChange} />}
 * </Champ>
 */
export function Champ({
  nom,
  libelle,
  aide,
  facultatif = false,
  desactive,
  className,
  compteur,
  groupe,
  children,
}: ChampProps) {
  const { idChamp, declarer } = useContexteFormulaire();
  const { trigger } = useFormContext();
  const { field, fieldState } = useController({ name: nom });
  React.useEffect(() => declarer(nom, libelle), [declarer, nom, libelle]);

  function changer(valeur: unknown) {
    field.onChange(valeur);
    // Corrigé, un champ perd son erreur à la frappe : à la sortie, le
    // formulaire bougerait entre l'appui et le relâchement du clic suivant.
    if (fieldState.error) void trigger(nom);
  }

  return (
    <FormField
      id={idChamp(nom)}
      label={libelle}
      help={aide}
      required={!facultatif}
      optional={facultatif}
      error={fieldState.error?.message}
      counter={compteur}
      group={groupe}
      className={className}
    >
      {(controle) =>
        children({
          ...controle,
          name: field.name,
          value: field.value ?? "",
          onChange: changer,
          onBlur: field.onBlur,
          ref: field.ref,
          disabled: desactive || undefined,
        })
      }
    </FormField>
  );
}

export type ChampTexteProps = ProprietesChamp &
  Pick<
    React.ComponentProps<"input">,
    "type" | "autoComplete" | "inputMode" | "maxLength" | "placeholder"
  >;

export function ChampTexte({
  type = "text",
  autoComplete = "off",
  inputMode,
  maxLength,
  placeholder,
  ...champ
}: ChampTexteProps) {
  return (
    <Champ {...champ}>
      {(controle) => (
        <Input
          {...controle}
          type={type}
          autoComplete={autoComplete}
          inputMode={inputMode}
          maxLength={maxLength}
          placeholder={placeholder}
        />
      )}
    </Champ>
  );
}

export function ChampZoneTexte({
  lignes = 4,
  maxLength,
  ...champ
}: ProprietesChamp & { lignes?: number; maxLength?: number }) {
  return (
    <Champ {...champ}>
      {(controle) => (
        <Textarea {...controle} rows={lignes} maxLength={maxLength} />
      )}
    </Champ>
  );
}

export type OptionChoix = {
  valeur: string;
  libelle: string;
  desactivee?: boolean;
};

/** Radix réserve la chaîne vide à « aucun choix ». */
const VIDE = "__vide__";

export type ChampChoixProps = ProprietesChamp & {
  options: readonly OptionChoix[];
  invite?: string;
  /** Libellé de l'option qui efface le choix (champ facultatif). */
  optionVide?: string;
};

/** Liste courte et fermée ; au-delà d'une dizaine, `ChampRecherche`. */
export function ChampChoix({
  options,
  invite = "Choisir…",
  optionVide,
  ...champ
}: ChampChoixProps) {
  return (
    <Champ {...champ}>
      {({ value, onChange, onBlur, ref, name, disabled, ...aria }) => (
        <Select
          name={name}
          value={value}
          disabled={disabled}
          onValueChange={(choix) => onChange(choix === VIDE ? "" : choix)}
          onOpenChange={(ouvert) => {
            if (!ouvert) onBlur();
          }}
        >
          <SelectTrigger {...aria} ref={ref}>
            <SelectValue placeholder={invite} />
          </SelectTrigger>
          <SelectContent>
            {optionVide ? (
              <SelectItem value={VIDE}>{optionVide}</SelectItem>
            ) : null}
            {options.map((option) => (
              <SelectItem
                key={option.valeur}
                value={option.valeur}
                disabled={option.desactivee}
              >
                {option.libelle}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      )}
    </Champ>
  );
}

export function ChampDate({
  min,
  max,
  ...champ
}: ProprietesChamp & { min?: string; max?: string }) {
  return (
    <Champ {...champ}>
      {(controle) => <DateField {...controle} min={min} max={max} />}
    </Champ>
  );
}

export function ChampMontant({
  devise,
  equivalent,
  ...champ
}: ProprietesChamp & {
  devise: Currency;
  equivalent?: { amount: string; currency: Currency };
}) {
  return (
    <Champ {...champ}>
      {(controle) => (
        <MoneyField {...controle} currency={devise} equivalent={equivalent} />
      )}
    </Champ>
  );
}

export function ChampNote({
  max = 20,
  ...champ
}: ProprietesChamp & { max?: number }) {
  return (
    <Champ {...champ}>
      {(controle) => <GradeField {...controle} max={max} showError={false} />}
    </Champ>
  );
}

type ChampBooleenProps = Omit<ProprietesChamp, "facultatif">;

type ControleBooleen = Omit<FieldControlProps, "aria-required"> & {
  ref: React.RefCallback<HTMLElement>;
  checked: boolean;
  onCheckedChange: (coche: boolean | "indeterminate") => void;
  onBlur: () => void;
  disabled?: boolean;
};

/** Relie une case ou un interrupteur au formulaire, libellé à droite. */
function ChampBooleen({
  nom,
  libelle,
  aide,
  desactive,
  className,
  children,
}: ChampBooleenProps & {
  children: (controle: ControleBooleen) => React.ReactNode;
}) {
  const { idChamp, declarer } = useContexteFormulaire();
  const { trigger } = useFormContext();
  const { field, fieldState } = useController({ name: nom });
  React.useEffect(() => declarer(nom, libelle), [declarer, nom, libelle]);
  const id = idChamp(nom);
  const erreur = fieldState.error?.message;

  return (
    <div className={cn("flex items-start gap-3", className)}>
      {children({
        id,
        ref: field.ref,
        checked: field.value === true,
        onCheckedChange: (coche) => {
          field.onChange(coche === true);
          if (fieldState.error) void trigger(nom);
        },
        onBlur: field.onBlur,
        disabled: desactive,
        "aria-invalid": erreur ? true : undefined,
        "aria-describedby": erreur
          ? `${id}-error`
          : aide
            ? `${id}-help`
            : undefined,
      })}
      <div className="flex flex-col gap-0.5">
        {/* 22 px : le libellé s'aligne sur la case. */}
        <label htmlFor={id} className="text-small leading-5.5 font-medium">
          {libelle}
        </label>
        {erreur ? (
          <p id={`${id}-error`} role="alert" className="text-caption text-danger">
            {erreur}
          </p>
        ) : aide ? (
          <p id={`${id}-help`} className="text-caption text-texte-2">
            {aide}
          </p>
        ) : null}
      </div>
    </div>
  );
}

/** Case à cocher ; la valeur du champ est un booléen. */
export function ChampCase(champ: ChampBooleenProps) {
  return (
    <ChampBooleen {...champ}>
      {(controle) => <Checkbox {...controle} />}
    </ChampBooleen>
  );
}

/** Interrupteur, pour un réglage actif ou non. */
export function ChampInterrupteur(champ: ChampBooleenProps) {
  return (
    <ChampBooleen {...champ}>
      {(controle) => <Switch {...controle} />}
    </ChampBooleen>
  );
}

/** Deux champs côte à côte à partir de 1024 px (guide § D.3). */
export function RangeeChamps({
  className,
  ...props
}: React.ComponentProps<"div">) {
  return (
    <div className={cn("grid gap-4 lg:grid-cols-2", className)} {...props} />
  );
}

export type ActionsFormulaireProps = {
  /** Libellé de l'action, à l'infinitif (« Enregistrer l'élève »). */
  libelle: string;
  libelleEnCours?: string;
  surAnnulation?: () => void;
  desactive?: boolean;
  children?: React.ReactNode;
};

/**
 * Boutons d'un formulaire, désactivés pendant l'envoi : l'action d'abord,
 * alignée sur les champs ; dans une fenêtre, à droite.
 */
export function ActionsFormulaire({
  libelle,
  libelleEnCours = "Enregistrement…",
  surAnnulation,
  desactive,
  children,
}: ActionsFormulaireProps) {
  const { formState } = useFormContext();
  const enCours = formState.isSubmitting;
  return (
    <div className="flex flex-col gap-2 pt-2 md:flex-row md:flex-wrap [[role=dialog]_&]:md:flex-row-reverse">
      <Button
        type="submit"
        size="lg"
        loading={enCours}
        loadingText={libelleEnCours}
        disabled={desactive}
      >
        {libelle}
      </Button>
      {surAnnulation ? (
        <Button
          type="button"
          variant="secondary"
          size="lg"
          disabled={enCours}
          onClick={surAnnulation}
        >
          Annuler
        </Button>
      ) : null}
      {children}
    </div>
  );
}

export type ChampRechercheProps<T> = ProprietesChamp &
  Omit<
    SelecteurRechercheProps<T>,
    "valeur" | "surChangement" | "id" | "disabled" | "className"
  > & {
    /** Élément déjà choisi, pour préremplir un formulaire de modification. */
    initial?: T | null;
    /** Prévient l'écran du choix (ex. charger les factures de l'élève). */
    surChoix?: (element: T | null) => void;
  };

/**
 * Choix avec recherche, dans une liste fournie (`options`) ou par l'API
 * (`chemin`). La valeur du champ est l'identifiant rendu par `cleDe`.
 *
 * @example
 * <ChampRecherche<EleveRef> nom="student_id" libelle="Élève" chemin="/students"
 *   cleDe={(e) => e.id} libelleDe={(e) => e.display_name} detailDe={(e) => e.matricule} />
 */
export function ChampRecherche<T>({
  nom,
  libelle,
  aide,
  facultatif,
  desactive,
  className,
  initial = null,
  surChoix,
  ...selecteur
}: ChampRechercheProps<T>) {
  const [choisi, setChoisi] = React.useState<T | null>(initial);
  return (
    <Champ {...{ nom, libelle, aide, facultatif, desactive, className }}>
      {({ value, onChange, ...controle }) => {
        // `reset()` du formulaire vide la valeur sans passer par le sélecteur.
        const retenu =
          choisi !== null && selecteur.cleDe(choisi) === value ? choisi : null;
        return (
          <SelecteurRecherche<T>
            {...(selecteur as SelecteurRechercheProps<T>)}
            {...controle}
            valeur={retenu}
            surChangement={(element) => {
              setChoisi(element);
              onChange(element ? selecteur.cleDe(element) : "");
              surChoix?.(element);
            }}
          />
        );
      }}
    </Champ>
  );
}

/** Quelques options courtes et visibles (cinq au plus) ; sinon `ChampChoix`. */
export function ChampSegmente({
  segments,
  ...champ
}: ProprietesChamp & { segments: readonly SegmentChoix[] }) {
  return (
    <Champ {...champ} groupe>
      {({ name, value, onChange, disabled, ...controle }) => (
        <ChoixSegmente
          {...controle}
          nom={name}
          libelle={champ.libelle}
          segments={segments}
          valeur={value || null}
          surChangement={onChange}
          desactive={disabled}
          className="self-start"
        />
      )}
    </Champ>
  );
}
