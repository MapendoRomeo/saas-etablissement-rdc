"use client";

/**
 * Inscription d'un nouvel élève sur une seule page : élève, tuteurs, classe.
 * L'API enregistre le tout en une transaction ; un doublon probable ou une
 * classe pleine demande une confirmation explicite.
 */

import * as React from "react";
import { useRouter } from "next/navigation";
import { useFieldArray, useWatch } from "react-hook-form";
import type { z } from "zod";
import { UserPlus } from "lucide-react";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { useAvertissementSortie } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Button } from "@/components/ui/button";
import { ApercuInscription } from "@/features/eleves/apercu-inscription";
import {
  BlocRepliable,
  ChampsComplementsEleve,
  ChampsIdentiteEleve,
} from "@/features/eleves/champs-eleve";
import { ChampsTuteur } from "@/features/eleves/champs-tuteur";
import { DialogueDoublons } from "@/features/eleves/dialogue-doublons";
import { AIDE_PREINSCRIPTION } from "@/features/eleves/dialogues-inscription";
import {
  LECTURES_ELEVES,
  optionsClasses,
  useClasses,
} from "@/features/eleves/donnees";
import {
  ELEVE_VIDE,
  LIEN_VIDE,
  lienPourApi,
  schemaNouvelEleve,
} from "@/features/eleves/schemas";
import type {
  DoublonsProbables,
  Eleve,
  Tuteur,
} from "@/features/eleves/types";
import { ErreurApi, useEcriture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";

type Sortie = z.output<typeof schemaNouvelEleve>;

const SANS_ACCORD = { confirm_duplicate: false, confirm_capacity: false };
const TUTEURS_MAX = 6;

type Attente =
  | { type: "doublons"; doublons: DoublonsProbables }
  | { type: "capacite"; message: string };

/** Les listes masquent le bouton sans ce droit ; l'adresse directe aussi. */
export function NouvelEleve() {
  const { peut } = usePermissions();
  return peut("student.create") ? <Inscription /> : <AccesRefuse />;
}

function Inscription() {
  const router = useRouter();
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const { classes, lecture: lectureClasses } = useClasses();
  const formulaire = useFormulaire({
    schema: schemaNouvelEleve,
    valeurs: {
      ...ELEVE_VIDE,
      matricule: "",
      guardians: [{ ...LIEN_VIDE, is_primary: true }],
      class_id: "",
      enrollment_date: aujourdhui(),
      draft: false,
    },
  });
  const { control, formState, setValue, getValues } = formulaire;
  const [classeChoisie, brouillon] = useWatch({
    control,
    name: ["class_id", "draft"],
  });
  const preinscription = brouillon && classeChoisie !== "";
  const tuteurs = useFieldArray({ control, name: "guardians" });
  // Seul le rang est suivi : la page ne se redessine pas à chaque lettre.
  const principal = useWatch({
    control,
    name: "guardians",
    compute: (liste) => liste.findIndex((tuteur) => tuteur.is_primary),
  });
  /** Fiches existantes reprises depuis le dialogue de doublons. */
  const [reprises, setReprises] = React.useState<Record<string, Tuteur>>({});
  const [attente, setAttente] = React.useState<Attente | null>(null);
  const accords = React.useRef(SANS_ACCORD);
  const refFormulaire = React.useRef<HTMLFormElement>(null);

  const creer = useEcriture<Record<string, unknown>, Eleve>({
    chemin: "/students",
    invalide: LECTURES_ELEVES,
    succes: (eleve) =>
      `${eleve.display_name} est enregistré, matricule ${eleve.matricule}.`,
    apresSucces: (eleve) => router.push(`/eleves/${eleve.id}`),
  });
  useAvertissementSortie(formState.isDirty && !creer.isSuccess);

  async function envoyer({ guardians, draft, ...eleve }: Sortie) {
    try {
      await creer.mutateAsync({
        ...eleve,
        ...(draft && eleve.class_id ? { draft } : {}),
        guardians: guardians.map(lienPourApi),
        ...accords.current,
      });
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "POSSIBLE_DUPLICATE") {
        setAttente({
          type: "doublons",
          doublons: erreur.data as DoublonsProbables,
        });
        return;
      }
      if (erreur instanceof ErreurApi && erreur.code === "CLASS_FULL") {
        setAttente({ type: "capacite", message: erreur.message });
        return;
      }
      accords.current = SANS_ACCORD;
      throw erreur;
    }
  }

  function reprendre(accord: Partial<typeof SANS_ACCORD>) {
    accords.current = { ...accords.current, ...accord };
    setAttente(null);
    refFormulaire.current?.requestSubmit();
  }

  function abandonner() {
    accords.current = SANS_ACCORD;
    setAttente(null);
  }

  function designerPrincipal(rang: number) {
    getValues("guardians").forEach((_, index) =>
      setValue(`guardians.${index}.is_primary`, index === rang, {
        shouldDirty: true,
      }),
    );
  }

  function retirerTuteur(rang: number) {
    tuteurs.remove(rang);
    if (rang === principal) designerPrincipal(0);
  }

  function reutiliser(rang: number, tuteur: Tuteur) {
    const ancien = getValues(`guardians.${rang}`);
    tuteurs.update(rang, {
      ...LIEN_VIDE,
      relationship_type: ancien.relationship_type,
      is_primary: ancien.is_primary,
      is_legal: ancien.is_legal,
      guardian_id: tuteur.id,
    });
    setReprises((avant) => ({ ...avant, [rang]: tuteur }));
    setAttente((avant) => {
      if (avant?.type !== "doublons") return avant;
      const reste = {
        ...avant.doublons,
        guardian_duplicates: avant.doublons.guardian_duplicates.filter(
          ({ index }) => index !== rang,
        ),
      };
      const vide =
        reste.guardian_duplicates.length === 0 &&
        reste.duplicates.length === 0 &&
        !reste.outside_scope_count;
      return vide ? null : { type: "doublons", doublons: reste };
    });
  }

  const inscriptible = peut("enrollment.create") && !lectureSeule;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Inscrire un élève" precision={annee?.name} />
      <Formulaire
        formulaire={formulaire}
        surEnvoi={envoyer}
        ref={refFormulaire}
        className="gap-6"
      >
        <div className="grid gap-14 xl:grid-cols-[minmax(0,40rem)_20rem]">
          <div className="flex min-w-0 flex-col gap-12">
            <SectionPage
              titre="Élève"
              aide="Son nom tel qu'il est écrit sur l'acte de naissance."
              className="gap-5"
            >
              <ChampsIdentiteEleve />
              <BlocRepliable titre="Autres renseignements (facultatif)">
                <ChampsComplementsEleve>
                  <ChampTexte
                    nom="matricule"
                    libelle="Matricule"
                    aide="Attribué automatiquement si vous laissez ce champ vide."
                    facultatif
                  />
                </ChampsComplementsEleve>
              </BlocRepliable>
            </SectionPage>

            <SectionPage
              titre="Tuteurs"
              aide="Au moins un tuteur. Le tuteur principal est contacté en premier."
              className="gap-6"
            >
              {tuteurs.fields.map((champ, rang) => (
                <fieldset
                  key={champ.id}
                  className="flex flex-col gap-5 border-t border-separateur pt-6 first-of-type:border-t-0 first-of-type:pt-0"
                >
                  <legend className="sr-only">Tuteur {rang + 1}</legend>
                  {tuteurs.fields.length > 1 ? (
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <label className="inline-flex min-h-11 items-center gap-2 text-small font-medium md:min-h-9">
                        <input
                          type="radio"
                          name="tuteur-principal"
                          className="size-4 accent-bouton"
                          checked={rang === principal}
                          onChange={() => designerPrincipal(rang)}
                        />
                        Tuteur principal
                      </label>
                      <Button variant="danger" onClick={() => retirerTuteur(rang)}>
                        Retirer ce tuteur
                      </Button>
                    </div>
                  ) : null}
                  <ChampsTuteur
                    prefixe={`guardians.${rang}.`}
                    existant={
                      reprises[rang]?.id === champ.guardian_id
                        ? reprises[rang]
                        : null
                    }
                  />
                </fieldset>
              ))}
              {tuteurs.fields.length < TUTEURS_MAX ? (
                <div>
                  <Button
                    variant="secondary"
                    onClick={() => tuteurs.append({ ...LIEN_VIDE })}
                  >
                    <UserPlus aria-hidden="true" className="size-4.5" />
                    Ajouter un autre tuteur
                  </Button>
                </div>
              ) : null}
            </SectionPage>

            <SectionPage
              titre="Inscription"
              aide={
                inscriptible
                  ? "Vous pourrez changer de classe plus tard, depuis la fiche."
                  : undefined
              }
              className="gap-5"
            >
              {!inscriptible ? (
                <Alerte
                  titre={
                    lectureSeule
                      ? "L'année affichée est clôturée."
                      : "Votre rôle ne permet pas d'inscrire dans une classe."
                  }
                >
                  L&apos;élève sera enregistré sans classe.
                </Alerte>
              ) : lectureClasses.isSuccess && classes.length === 0 ? (
                <Alerte titre="Aucune classe n'est ouverte cette année.">
                  L&apos;élève sera enregistré sans classe ; vous l&apos;inscrirez
                  depuis sa fiche.
                </Alerte>
              ) : (
                <>
                  <RangeeChamps>
                    <ChampChoix
                      nom="class_id"
                      libelle="Classe"
                      options={optionsClasses(classes)}
                      optionVide="Sans classe pour l'instant"
                      invite="Choisir la classe"
                      facultatif
                    />
                    <ChampDate
                      nom="enrollment_date"
                      libelle="Date d'inscription"
                      max={aujourdhui()}
                    />
                  </RangeeChamps>
                  {classeChoisie ? (
                    <ChampCase
                      nom="draft"
                      libelle="Préinscription, dossier incomplet"
                      aide={AIDE_PREINSCRIPTION}
                    />
                  ) : null}
                </>
              )}
            </SectionPage>

            <ActionsFormulaire
              libelle={
                preinscription ? "Préinscrire l'élève" : "Inscrire l'élève"
              }
              libelleEnCours="Inscription…"
              desactive={creer.isSuccess}
              surAnnulation={() => router.push("/eleves")}
            />
          </div>
          <ApercuInscription classes={classes} reprises={reprises} />
        </div>
      </Formulaire>

      <DialogueDoublons
        doublons={attente?.type === "doublons" ? attente.doublons : null}
        libelleConfirmation="Créer une nouvelle fiche"
        surAnnulation={abandonner}
        surConfirmation={() => reprendre({ confirm_duplicate: true })}
        surReutilisation={reutiliser}
      />
      <ConfirmDialog
        open={attente?.type === "capacite"}
        onOpenChange={(ouvert) => {
          if (!ouvert) abandonner();
        }}
        title="Dépasser la capacité de la classe ?"
        description={attente?.type === "capacite" ? attente.message : null}
        confirmLabel="Inscrire quand même"
        cancelLabel="Choisir une autre classe"
        onConfirm={() => reprendre({ confirm_capacity: true })}
      />
    </CorpsPage>
  );
}
