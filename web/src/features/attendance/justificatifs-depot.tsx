"use client";

/**
 * Dépôt d'un justificatif d'absence, avec sa pièce : par l'école, qui choisit
 * l'élève, ou par un parent pour son enfant (US-10-04, UC-ATT-004).
 */

import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampDate,
  ChampRecherche,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Televersement } from "@/components/patterns/televersement";
import {
  FICHIERS_ADMIS,
  useEnvoiPiece,
} from "@/features/attendance/justificatifs-piece";
import type { Justificatif, RefEleve } from "@/features/attendance/types";
import { useEcriture, useInvalider } from "@/lib/api/requetes";

const schema = z
  .object({
    student_id: choixRequis("Choisissez l'élève."),
    start_date: dateRequise("Indiquez le premier jour d'absence."),
    end_date: dateRequise("Indiquez le dernier jour d'absence."),
    reason: texteRequis("Indiquez le motif.", 1000).refine(
      (motif) => motif.length >= 3,
      "Précisez le motif en quelques mots.",
    ),
    piece: z.custom<File | null>(
      (valeur) => valeur === null || valeur instanceof File,
    ),
  })
  .refine(({ start_date, end_date }) => start_date <= end_date, {
    path: ["end_date"],
    message: "La fin ne peut pas précéder le début.",
  });
type Saisie = z.output<typeof schema>;

export function FormulaireJustificatif({
  eleveId,
  jour = "",
  piecesAdmises,
  aide,
  libelle,
  succes,
  surFin,
}: {
  /** Élève déjà connu ; sinon le formulaire le demande. */
  eleveId?: string;
  /** Jour proposé pour le début et la fin de l'absence. */
  jour?: string;
  piecesAdmises: boolean;
  /** Qui lira le motif. */
  aide: string;
  libelle: string;
  succes: string;
  surFin: () => void;
}) {
  const invalider = useInvalider();
  const { part, envoyer } = useEnvoiPiece();
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      student_id: eleveId ?? "",
      start_date: jour,
      end_date: jour,
      reason: "",
      piece: null,
    },
  });
  const enregistrer = useEcriture<Omit<Saisie, "piece">, Justificatif>({
    chemin: "/attendance/justifications",
  });

  async function deposer({ piece, ...demande }: Saisie) {
    const cree = await enregistrer.mutateAsync(demande);
    const envoi = piece ? await envoyer(cree.id, piece) : null;
    // La demande est enregistrée : une pièce perdue en route se joint ensuite.
    if (envoi && !envoi.ok) {
      toast.error(`Justificatif enregistré sans sa pièce. ${envoi.motif}`);
    } else {
      toast.success(succes);
    }
    surFin();
    void invalider("/attendance/justifications");
  }

  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={deposer}
      correspondances={{ enrollment_id: "student_id" }}
    >
      {eleveId ? null : (
        <ChampRecherche<RefEleve>
          nom="student_id"
          libelle="Élève"
          invite="Nom ou matricule"
          chemin="/students"
          cleDe={(eleve) => eleve.id}
          libelleDe={(eleve) => eleve.display_name}
          detailDe={(eleve) => eleve.matricule}
        />
      )}
      <RangeeChamps>
        <ChampDate nom="start_date" libelle="Premier jour" />
        <ChampDate nom="end_date" libelle="Dernier jour" />
      </RangeeChamps>
      <ChampZoneTexte nom="reason" libelle="Motif" aide={aide} maxLength={1000} />
      {piecesAdmises ? (
        <Champ
          nom="piece"
          libelle="Pièce"
          facultatif
          aide="Un certificat médical, une convocation, un mot signé."
        >
          {({ value, onChange, disabled }) => {
            const fichier = value as unknown as File | "";
            return (
              <Televersement
                libelle="Choisir un fichier"
                {...FICHIERS_ADMIS}
                fichiers={
                  fichier
                    ? [
                        {
                          id: "piece",
                          nom: fichier.name,
                          taille: fichier.size,
                          etat: part === null ? "pret" : "envoi",
                          progression: part ?? undefined,
                        },
                      ]
                    : []
                }
                desactive={disabled || part !== null}
                surDepot={([choisi]) => onChange(choisi ?? null)}
                surRetrait={part === null ? () => onChange(null) : undefined}
              />
            );
          }}
        </Champ>
      ) : null}
      <ActionsFormulaire
        libelle={libelle}
        libelleEnCours={
          part === null
            ? undefined
            : part >= 1
              ? "Vérification…"
              : `Envoi… ${Math.round(part * 100)} %`
        }
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
