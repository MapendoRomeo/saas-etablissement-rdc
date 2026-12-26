"use client";

/**
 * Formulaire de l'application : React Hook Form + Zod, branchés sur les champs
 * du design system (guide frontend § B.3, § C.5).
 *
 * Un champ se valide quand on le quitte, puis à chaque frappe ; l'envoi refusé
 * mène au résumé en tête, et les erreurs de l'API rejoignent leur champ. La
 * saisie n'est jamais perdue sur un échec.
 */

import * as React from "react";
import { zodResolver } from "@hookform/resolvers/zod";
import {
  FormProvider,
  useForm,
  type DefaultValues,
  type FieldErrors,
  type FieldPath,
  type FieldValues,
  type UseFormReturn,
} from "react-hook-form";
import type { z } from "zod";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { AlerteErreur } from "@/components/patterns/alerte";
import {
  estErreurApi,
  repartirDetails,
} from "@/components/formulaire/erreurs-serveur";
import { cn } from "@/lib/utils";

type Contexte = {
  idChamp: (nom: string) => string;
  declarer: (nom: string, libelle: string) => () => void;
};

const ContexteFormulaire = React.createContext<Contexte | null>(null);

export function useContexteFormulaire(): Contexte {
  const contexte = React.useContext(ContexteFormulaire);
  if (!contexte) {
    throw new Error("Un champ doit être placé dans un Formulaire.");
  }
  return contexte;
}

export type OptionsFormulaire<
  TEntree extends FieldValues,
  TSortie extends FieldValues,
> = {
  schema: z.ZodType<TSortie, TEntree>;
  /** Valeurs initiales : une par champ, `""` pour un champ vide. */
  valeurs: DefaultValues<TEntree>;
};

/** État d'un formulaire typé par son schéma Zod. */
export function useFormulaire<
  TEntree extends FieldValues,
  TSortie extends FieldValues,
>({
  schema,
  valeurs,
}: OptionsFormulaire<TEntree, TSortie>): UseFormReturn<
  TEntree,
  unknown,
  TSortie
> {
  return useForm<TEntree, unknown, TSortie>({
    resolver: zodResolver(schema),
    defaultValues: valeurs,
    // `Champ` revalide en plus à la frappe un champ déjà en erreur. Le mode
    // `onTouched` le ferait aussi, mais il signale en erreur toutes les lignes
    // d'une liste dès qu'on en ajoute une.
    mode: "onBlur",
    reValidateMode: "onChange",
    // Le focus va au résumé, qui renvoie vers chaque champ.
    shouldFocusError: false,
  });
}

type Echec = { message: string; details: string[]; requestId?: string };

function aplatir(
  erreurs: FieldErrors,
  prefixe = "",
): { nom: string; message: string }[] {
  return Object.entries(erreurs).flatMap(([cle, erreur]) => {
    if (!erreur || cle === "root") return [];
    const nom = prefixe ? `${prefixe}.${cle}` : cle;
    if (typeof erreur.message === "string") {
      return [{ nom, message: erreur.message }];
    }
    return typeof erreur === "object"
      ? aplatir(erreur as FieldErrors, nom)
      : [];
  });
}

export type FormulaireProps<
  TEntree extends FieldValues,
  TSortie extends FieldValues,
> = Omit<React.ComponentProps<"form">, "onSubmit"> & {
  formulaire: UseFormReturn<TEntree, unknown, TSortie>;
  /**
   * Reçoit les valeurs validées. Une `ErreurApi` levée (par exemple par
   * `mutateAsync`) est affichée et répartie sur les champs.
   */
  surEnvoi: (valeurs: TSortie) => unknown;
  /** Relie un champ de l'API à un champ d'écran d'un autre nom. */
  correspondances?: Readonly<Record<string, string>>;
};

export function Formulaire<
  TEntree extends FieldValues,
  TSortie extends FieldValues,
>({
  formulaire,
  surEnvoi,
  correspondances,
  className,
  children,
  ...props
}: FormulaireProps<TEntree, TSortie>) {
  const prefixe = React.useId();
  const resume = React.useRef<HTMLDivElement>(null);
  const [echec, setEchec] = React.useState<Echec | null>(null);
  const [libelles, setLibelles] = React.useState<ReadonlyMap<string, string>>(
    () => new Map(),
  );
  const [refus, setRefus] = React.useState(0);
  const refusTraite = React.useRef(0);
  const { errors, submitCount } = formulaire.formState;

  const contexte = React.useMemo<Contexte>(
    () => ({
      idChamp: (nom) => `${prefixe}${nom}`,
      declarer: (nom, libelle) => {
        setLibelles((avant) => new Map(avant).set(nom, libelle));
        return () =>
          setLibelles((avant) => {
            const apres = new Map(avant);
            apres.delete(nom);
            return apres;
          });
      },
    }),
    [prefixe],
  );

  const soumettre = formulaire.handleSubmit(
    async (valeurs) => {
      setEchec(null);
      try {
        await surEnvoi(valeurs);
      } catch (erreur) {
        if (!estErreurApi(erreur)) throw erreur;
        const { champs, autres } = repartirDetails(
          erreur.details,
          (champ) => libelles.has(champ),
          correspondances,
        );
        for (const [champ, message] of Object.entries(champs)) {
          formulaire.setError(champ as FieldPath<TEntree>, {
            type: "serveur",
            message,
          });
        }
        // Chaque refus est écrit sous son champ et dans le résumé : un titre
        // général n'ajouterait rien.
        const toutPlace =
          autres.length === 0 &&
          (erreur.code === "VALIDATION_ERROR" ||
            Object.values(champs).includes(erreur.message));
        if (toutPlace && Object.keys(champs).length > 0) {
          setRefus((n) => n + 1);
          return;
        }
        setEchec({
          message: erreur.message,
          details: autres,
          // La référence sert au support : inutile sur un refus que
          // l'utilisateur peut corriger lui-même.
          requestId: erreur.statut >= 500 ? erreur.requestId : undefined,
        });
        setRefus((n) => n + 1);
      }
    },
    () => {
      setEchec(null);
      setRefus((n) => n + 1);
    },
  );

  // Dans l'ordre des champs à l'écran, qui est celui de leur déclaration.
  const ordre = Array.from(libelles.keys());
  const rang = (nom: string) =>
    ordre.includes(nom) ? ordre.indexOf(nom) : ordre.length;
  const erreursChamps: FormErrorSummaryItem[] =
    submitCount > 0
      ? aplatir(errors)
          .sort((a, b) => rang(a.nom) - rang(b.nom))
          .map(({ nom, message }) => ({
            fieldId: contexte.idChamp(nom),
            label: libelles.get(nom),
            message,
          }))
      : [];

  // React Hook Form publie les erreurs après avoir signalé le refus : un résumé
  // encore vide est masqué et ne peut pas prendre le focus. Un refus n'est
  // traité qu'une fois, pour ne pas interrompre la correction qui suit.
  const resumeAffiche = echec !== null || erreursChamps.length > 0;
  React.useEffect(() => {
    if (!resumeAffiche || refusTraite.current === refus) return;
    refusTraite.current = refus;
    resume.current?.focus();
  }, [refus, resumeAffiche]);

  return (
    <FormProvider {...formulaire}>
      <ContexteFormulaire.Provider value={contexte}>
        <form
          noValidate
          onSubmit={(evenement) => {
            // Un formulaire dans une modale ne doit pas soumettre son parent.
            evenement.stopPropagation();
            void soumettre(evenement);
          }}
          className={cn("flex flex-col gap-6", className)}
          {...props}
        >
          <div
            ref={resume}
            tabIndex={-1}
            className="flex flex-col gap-3 outline-none empty:hidden"
          >
            {echec ? (
              <AlerteErreur
                titre={echec.message}
                details={echec.details}
                requestId={echec.requestId}
              />
            ) : null}
            {erreursChamps.length > 0 ? (
              <FormErrorSummary
                errors={erreursChamps}
                title={
                  erreursChamps.length > 1
                    ? `${erreursChamps.length} champs sont à corriger.`
                    : "Un champ est à corriger."
                }
              />
            ) : null}
          </div>
          {children}
        </form>
      </ContexteFormulaire.Provider>
    </FormProvider>
  );
}
