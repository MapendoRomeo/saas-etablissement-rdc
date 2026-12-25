"use client";

/**
 * Congé, suspension, départ, reprise et archivage (US-08-05). Le dialogue
 * montre d'abord ce que l'API retirera, puis demande la confirmation.
 */

import * as React from "react";
import { z } from "zod";
import {
  ChampCase,
  ChampDate,
  ChampTexte,
  Formulaire,
  dateRequise,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { periode, pluriel } from "@/features/personnel/libelles";
import type {
  EffetsStatut,
  Employe,
  StatutEmploye,
} from "@/features/personnel/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";

type Transition = {
  libelle: string;
  titre: (nom: string) => string;
  explication: string;
  confirmer: string;
  motif: "requis" | "facultatif" | "sans";
  destructive?: boolean;
  permission: string;
};

const DIRECTION = "employee.archive";

const SUSPENSION: Transition = {
  libelle: "Suspendre",
  titre: (nom) => `Suspendre ${nom} ?`,
  explication:
    "L'effet est immédiat. L'historique est conservé et la suspension peut être levée.",
  confirmer: "Suspendre",
  motif: "requis",
  destructive: true,
  permission: DIRECTION,
};
const DEPART: Transition = {
  libelle: "Terminer la collaboration",
  titre: (nom) => `Terminer la collaboration avec ${nom} ?`,
  explication: "L'effet est immédiat. L'historique est conservé.",
  confirmer: "Terminer la collaboration",
  motif: "requis",
  destructive: true,
  permission: DIRECTION,
};
const TRANSITIONS: Partial<
  Record<`${StatutEmploye}>${StatutEmploye}`, Transition>
> = {
  "active>on_leave": {
    libelle: "Mettre en congé",
    titre: (nom) => `Mettre ${nom} en congé ?`,
    explication:
      "Son contrat, ses cours et son accès restent en place. Pensez à confier ses cours à un remplaçant si l'absence dure.",
    confirmer: "Mettre en congé",
    motif: "facultatif",
    permission: "employee.update",
  },
  "on_leave>active": {
    libelle: "Reprise du travail",
    titre: (nom) => `${nom} reprend le travail ?`,
    explication: "La fiche repasse au statut « Actif ».",
    confirmer: "Enregistrer la reprise",
    motif: "sans",
    permission: "employee.update",
  },
  "suspended>active": {
    libelle: "Lever la suspension",
    titre: (nom) => `Lever la suspension de ${nom} ?`,
    explication:
      "Le contrat reprend. Les cours confiés à quelqu'un d'autre entre-temps ne sont pas repris.",
    confirmer: "Lever la suspension",
    motif: "sans",
    permission: DIRECTION,
  },
  "terminated>active": {
    libelle: "Réembaucher",
    titre: (nom) => `Réembaucher ${nom} ?`,
    explication:
      "La fiche et son historique sont repris. Un nouveau contrat sera nécessaire.",
    confirmer: "Réembaucher",
    motif: "sans",
    permission: DIRECTION,
  },
  "archived>terminated": {
    libelle: "Restaurer la fiche",
    titre: (nom) => `Restaurer la fiche de ${nom} ?`,
    explication: "Elle réapparaît dans la liste, au statut « Parti ».",
    confirmer: "Restaurer",
    motif: "sans",
    permission: DIRECTION,
  },
  "terminated>archived": {
    libelle: "Archiver la fiche",
    titre: (nom) => `Archiver la fiche de ${nom} ?`,
    explication:
      "Elle quitte la liste courante et ne se modifie plus. Rien n'est effacé, et elle peut être restaurée.",
    confirmer: "Archiver",
    motif: "facultatif",
    permission: DIRECTION,
  },
  "active>suspended": SUSPENSION,
  "on_leave>suspended": SUSPENSION,
  "active>terminated": DEPART,
  "on_leave>terminated": DEPART,
  "suspended>terminated": DEPART,
};

/** Changements possibles depuis un statut, dans l'ordre du menu. */
export function transitionsDepuis(
  statut: StatutEmploye,
): { vers: StatutEmploye; transition: Transition }[] {
  const cibles: StatutEmploye[] = [
    "active",
    "on_leave",
    "archived",
    "suspended",
    "terminated",
  ];
  return cibles.flatMap((vers) => {
    const transition = TRANSITIONS[`${statut}>${vers}`];
    return transition ? [{ vers, transition }] : [];
  });
}

const EFFETS_COURS = {
  suspended: "suspendu",
  ended: "retiré",
  restored: "repris",
} as const;

function ListeEffets({ effets }: { effets: EffetsStatut }) {
  const { courses, homerooms, contracts, contract_count, account } = effets;
  const lignes: React.ReactNode[] = [
    ...courses.map((cours) => (
      <>
        {cours.subject.name}, {cours.class.display_name} : cours{" "}
        {EFFETS_COURS[cours.effect]}
        {cours.effect === "restored" ? "" : ", à confier à quelqu'un"}
      </>
    )),
    ...homerooms.map((classe) => (
      <>{classe.class.display_name} : la classe n&apos;aura plus de titulaire</>
    )),
    ...(contracts ?? []).map((contrat) => (
      <>
        {contrat.contract_type},{" "}
        {periode(contrat.start_date, contrat.end_date).toLowerCase()} : contrat{" "}
        {
          { suspended: "suspendu", ended: "terminé", restored: "repris" }[
            contrat.effect
          ]
        }
      </>
    )),
    ...(!contracts && contract_count > 0
      ? [<>{pluriel(contract_count, "contrat concerné", "contrats concernés")}</>]
      : []),
    ...(account?.effect === "blocked"
      ? [
          <>
            {account.email ?? "Son compte"} : accès coupé
            {account.active_sessions > 0
              ? `, ${pluriel(account.active_sessions, "session fermée", "sessions fermées")}`
              : ""}
            {account.is_family
              ? ". Cette personne suit aussi un élève : l'espace famille est coupé avec le reste"
              : ""}
          </>,
        ]
      : []),
  ];
  if (lignes.length === 0) {
    return (
      <p className="text-small text-texte-2">
        Aucun cours, contrat ni compte n&apos;est touché.
      </p>
    );
  }
  return (
    <ul
      aria-label="Ce qui va changer"
      className="flex max-h-60 list-disc flex-col gap-1 overflow-y-auto pl-5 text-small"
    >
      {lignes.map((ligne, index) => (
        <li key={index}>{ligne}</li>
      ))}
    </ul>
  );
}

type Saisie = {
  effective_date: string;
  reason: string | null;
  garder_famille: boolean;
  rouvrir_compte: boolean;
};

function FormulaireStatut({
  employe,
  vers,
  transition,
  effets,
  surFin,
}: {
  employe: Employe;
  vers: StatutEmploye;
  transition: Transition;
  effets: EffetsStatut;
  surFin: () => void;
}) {
  const { account } = effets;
  const gardable =
    account?.effect === "blocked" && account.can_keep_family_access;
  const rouvrable = account?.effect === "restorable";
  const formulaire = useFormulaire({
    schema: z.object({
      effective_date: dateRequise("Indiquez la date d'effet."),
      reason: texteOptionnel(500).refine(
        (motif) => transition.motif !== "requis" || motif !== null,
        "Indiquez le motif.",
      ),
      garder_famille: z.boolean(),
      rouvrir_compte: z.boolean(),
    }),
    valeurs: {
      effective_date: aujourdhui(),
      reason: "",
      garder_famille: gardable === true,
      rouvrir_compte: rouvrable,
    },
  });
  const changer = useEcriture<Saisie, Employe>({
    chemin: `/staff/employees/${employe.id}/status`,
    corps: ({ effective_date, reason, garder_famille, rouvrir_compte }) => ({
      status: vers,
      effective_date,
      reason,
      version: employe.version,
      account_action:
        rouvrable && rouvrir_compte
          ? "restore"
          : gardable && garder_famille
            ? "keep"
            : undefined,
    }),
    invalide: ["/staff", "/payroll", "/academics/classes"],
    succes: "Statut mis à jour.",
    apresSucces: surFin,
  });
  const enCours = formulaire.formState.isSubmitting;

  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={changer.mutateAsync}
      className="gap-4"
    >
      <ListeEffets effets={effets} />
      {transition.destructive ? (
        <ChampDate
          nom="effective_date"
          libelle="Date d'effet"
          min={employe.hire_date}
          max={aujourdhui()}
          className="max-w-45"
        />
      ) : null}
      {transition.motif !== "sans" ? (
        <ChampTexte
          nom="reason"
          libelle="Motif"
          facultatif={transition.motif === "facultatif"}
        />
      ) : null}
      {gardable ? (
        <ChampCase
          nom="garder_famille"
          libelle="Garder l'accès à l'espace famille"
          aide="Ce compte n'a plus de rôle professionnel et suit un élève."
        />
      ) : null}
      {rouvrable ? (
        <ChampCase
          nom="rouvrir_compte"
          libelle="Rouvrir l'accès au compte"
          aide="La personne devra se reconnecter."
        />
      ) : null}
      <DialogFooter>
        <Button
          type="button"
          variant="secondary"
          disabled={enCours}
          onClick={surFin}
        >
          Annuler
        </Button>
        <Button
          type="submit"
          variant={transition.destructive ? "destructive" : "primary"}
          loading={enCours}
        >
          {transition.confirmer}
        </Button>
      </DialogFooter>
    </Formulaire>
  );
}

export function DialogueStatut({
  employe,
  vers,
  surFermeture,
}: {
  employe: Employe;
  /** Statut demandé ; `null` : dialogue fermé. */
  vers: StatutEmploye | null;
  surFermeture: () => void;
}) {
  const transition = vers
    ? TRANSITIONS[`${employe.status}>${vers}`]
    : undefined;
  const lecture = useLecture<EffetsStatut>(
    transition ? `/staff/employees/${employe.id}/status-impact` : null,
    // Toujours relu : un cours a pu être confié depuis la dernière ouverture.
    { parametres: { status: vers }, fraicheur: 0 },
  );
  return (
    <Dialog
      open={transition !== undefined}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      {transition && vers ? (
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{transition.titre(employe.display_name)}</DialogTitle>
            <DialogDescription>{transition.explication}</DialogDescription>
          </DialogHeader>
          <EtatLecture
            lecture={lecture}
            titreErreur="Les conséquences n'ont pas pu être vérifiées."
            chargement={
              <p role="status" className="py-4 text-small text-texte-2">
                Vérification des cours, du contrat et du compte…
              </p>
            }
          >
            {(effets) => (
              <FormulaireStatut
                key={vers}
                employe={employe}
                vers={vers}
                transition={transition}
                effets={effets}
                surFin={surFermeture}
              />
            )}
          </EtatLecture>
        </DialogContent>
      ) : null}
    </Dialog>
  );
}
