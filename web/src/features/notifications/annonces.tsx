"use client";

import * as React from "react";
import { Megaphone } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { appelApi } from "@/lib/api/client";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDateHeure } from "@/lib/format";
import type { Annonce, CiblesAnnonce, SaisieAnnonce } from "./types";

const CHEMIN = "/notifications/announcements";

/** Annonces déjà envoyées, et formulaire d'envoi. */
export function AnnoncesNotifications() {
  const [ouvert, setOuvert] = React.useState(false);
  const [lue, setLue] = React.useState<Annonce | null>(null);
  const liste = useListe<Annonce>(CHEMIN);
  const ecrire = (
    <Button onClick={() => setOuvert(true)}>
      <Megaphone aria-hidden="true" className="size-4.5" />
      Écrire une annonce
    </Button>
  );

  return (
    <>
      <TableauListe
        liste={liste}
        legende="Annonces envoyées"
        entite={{ singulier: "annonce envoyée", pluriel: "annonces envoyées" }}
        // Pendant le premier chargement, le bouton changerait de place sous le
        // doigt si la liste se révélait vide.
        commandes={liste.lecture.isPending ? null : ecrire}
        cle={(annonce) => annonce.id}
        vide={
          <EmptyState
            title="Aucune annonce n'a encore été envoyée."
            description="Une annonce arrive dans la boîte de chaque destinataire."
            action={ecrire}
          />
        }
        colonnes={[
          {
            cle: "title",
            titre: "Annonce",
            rendu: (annonce) => (
              <button
                type="button"
                onClick={() => setLue(annonce)}
                className="text-left font-semibold text-texte-1 hover:text-action hover:underline"
              >
                {annonce.title}
              </button>
            ),
          },
          { cle: "cible", titre: "Destinataires", rendu: decrireCible },
          {
            cle: "recipient_count",
            titre: "Comptes",
            alignement: "droite",
            mobile: "precision",
            rendu: (annonce) => annonce.recipient_count,
          },
          {
            cle: "author",
            titre: "Auteur",
            mobile: "precision",
            rendu: (annonce) => annonce.author.label ?? "—",
          },
          {
            cle: "created_at",
            titre: "Envoyée le",
            rendu: (annonce) => formatDateHeure(annonce.created_at),
          },
        ]}
      />
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent
          titre="Écrire une annonce"
          description="Elle est envoyée aussitôt et ne peut pas être reprise."
        >
          <CiblesEtFormulaire surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
      <Sheet open={lue !== null} onOpenChange={(o) => !o && setLue(null)}>
        {lue ? (
          <SheetContent
            titre={lue.title}
            description={`${decrireCible(lue)} · ${formatDateHeure(lue.created_at)}`}
          >
            <p className="text-body whitespace-pre-line">{lue.body}</p>
          </SheetContent>
        ) : null}
      </Sheet>
    </>
  );
}

function decrireCible(annonce: Annonce): string {
  const classes = annonce.classes.map((classe) => classe.display_name);
  const roles = annonce.roles.map((role) => role.name);
  if (classes.length === 0) return roles.join(", ");
  return [classes.join(", "), roles.join(", ")].filter(Boolean).join(" · ");
}

function CiblesEtFormulaire({ surFin }: { surFin: () => void }) {
  const cibles = useLecture<CiblesAnnonce>(`${CHEMIN}/targets`);
  return (
    <EtatLecture
      lecture={cibles}
      titreErreur="Les destinataires possibles n'ont pas pu être chargés."
    >
      {(donnees) => <FormulaireAnnonce cibles={donnees} surFin={surFin} />}
    </EtatLecture>
  );
}

const schema = z
  .object({
    title: texteRequis("Indiquez le titre de l'annonce.", 160),
    body: texteRequis("Écrivez le message.", 1000),
    class_ids: z.array(z.string()),
    roles: z.array(z.string()),
  })
  .refine((saisie) => saisie.class_ids.length + saisie.roles.length > 0, {
    path: ["class_ids"],
    message: "Choisissez au moins une classe ou un groupe.",
  });

function FormulaireAnnonce({
  cibles,
  surFin,
}: {
  cibles: CiblesAnnonce;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { title: "", body: "", class_ids: [], roles: [] },
  });
  const envoyer = useEcriture<SaisieAnnonce, Annonce>({
    chemin: CHEMIN,
    idempotente: true,
    invalide: ["/notifications"],
    succes: ({ recipient_count: comptes }) =>
      `Annonce envoyée à ${comptes} compte${comptes > 1 ? "s" : ""}.`,
    apresSucces: surFin,
  });
  const [classes, roles] = formulaire.watch(["class_ids", "roles"]);
  // Une classe choisie limite les groupes à ceux qui s'y rattachent.
  const rolesPossibles = cibles.roles.filter(
    (role) => (classes.length > 0 ? role.with_classes : cibles.whole_school),
  );

  return (
    <Formulaire formulaire={formulaire} surEnvoi={envoyer.mutateAsync}>
      <ChampTexte nom="title" libelle="Titre" maxLength={160} />
      <ChampZoneTexte nom="body" libelle="Message" lignes={6} maxLength={1000} />
      {cibles.classes.length > 0 ? (
        <Champ
          nom="class_ids"
          libelle="Classes"
          facultatif
          aide="Les élèves et leurs tuteurs vérifiés sont prévenus."
        >
          {({ value, onChange, id }) => (
            <CasesAChoisir
              id={id}
              libelle="Classes"
              options={cibles.classes.map((classe) => ({
                valeur: classe.id,
                libelle: classe.display_name,
              }))}
              valeurs={value as unknown as string[]}
              surChangement={(choisies) => {
                onChange(choisies);
                if (choisies.length > 0) {
                  formulaire.setValue(
                    "roles",
                    roles.filter((code) =>
                      cibles.roles.some(
                        (role) => role.code === code && role.with_classes,
                      ),
                    ),
                  );
                }
              }}
            />
          )}
        </Champ>
      ) : null}
      {rolesPossibles.length > 0 ? (
        <Champ
          nom="roles"
          libelle="Groupes"
          facultatif
          aide={
            classes.length > 0
              ? "Sans choix : tuteurs et élèves des classes cochées."
              : "Tous les membres de l'établissement qui ont ce rôle."
          }
        >
          {({ value, onChange, id }) => (
            <CasesAChoisir
              id={id}
              libelle="Groupes"
              options={rolesPossibles.map((role) => ({
                valeur: role.code,
                libelle: role.name,
              }))}
              valeurs={value as unknown as string[]}
              surChangement={onChange}
            />
          )}
        </Champ>
      ) : null}
      <Apercu classes={classes} roles={roles} />
      <ActionsFormulaire
        libelle="Envoyer l'annonce"
        libelleEnCours="Envoi…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function CasesAChoisir({
  id,
  libelle,
  options,
  valeurs,
  surChangement,
}: {
  id: string;
  libelle: string;
  options: { valeur: string; libelle: string }[];
  valeurs: string[];
  surChangement: (valeurs: string[]) => void;
}) {
  return (
    <div
      id={id}
      role="group"
      aria-label={libelle}
      className="grid gap-x-6 sm:grid-cols-2"
    >
      {options.map((option) => (
        <label
          key={option.valeur}
          className="flex min-h-11 cursor-pointer items-center gap-2.5 text-small md:min-h-9"
        >
          <Checkbox
            checked={valeurs.includes(option.valeur)}
            onCheckedChange={(cochee) =>
              surChangement(
                cochee === true
                  ? [...valeurs, option.valeur]
                  : valeurs.filter((valeur) => valeur !== option.valeur),
              )
            }
          />
          {option.libelle}
        </label>
      ))}
    </div>
  );
}

/** Nombre de comptes atteints, demandé à l'API après une pause. */
function Apercu({ classes, roles }: { classes: string[]; roles: string[] }) {
  const cible = JSON.stringify({ class_ids: classes, roles });
  const vide = classes.length + roles.length === 0;
  const [compte, setCompte] = React.useState<{
    cible: string;
    texte: string;
  } | null>(null);

  React.useEffect(() => {
    if (vide) return;
    const controleur = new AbortController();
    const minuterie = setTimeout(async () => {
      const reponse = await appelApi<{ recipient_count: number }>(
        "POST",
        `${CHEMIN}/preview`,
        { corps: JSON.parse(cible), signal: controleur.signal },
      );
      if (controleur.signal.aborted) return;
      const nombre = reponse.ok ? reponse.donnees.recipient_count : null;
      setCompte({
        cible,
        texte:
          nombre === null
            ? "Le nombre de destinataires n'a pas pu être calculé."
            : nombre === 0
              ? "Aucun compte actif ne correspond : rien ne sera envoyé."
              : `${nombre} compte${nombre > 1 ? "s" : ""} recevr${nombre > 1 ? "ont" : "a"} cette annonce.`,
      });
    }, 400);
    return () => {
      controleur.abort();
      clearTimeout(minuterie);
    };
  }, [cible, vide]);

  return (
    <p role="status" className="min-h-5 text-small text-texte-2">
      {!vide && compte?.cible === cible ? compte.texte : ""}
    </p>
  );
}
