"use client";

/** Justificatifs d'absence : dépôt et décision (US-10-04, UX-ATT-04). */

import * as React from "react";
import { Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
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
import { AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { FormField } from "@/components/patterns/form-field";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { ListeDefinitions } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { Textarea } from "@/components/ui/textarea";
import {
  ETATS_JUSTIFICATIF,
  plage,
  pluriel,
} from "@/features/attendance/libelles";
import type { Justificatif, RefEleve } from "@/features/attendance/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDateHeure } from "@/lib/format";

export function Justificatifs() {
  const [depot, setDepot] = React.useState(false);
  const [ouvert, setOuvert] = React.useState<Justificatif | null>(null);
  const liste = useListe<Justificatif>("/attendance/justifications", {
    filtres: ["status"],
  });
  const nouveau = (
    <Button onClick={() => setDepot(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Enregistrer un justificatif
    </Button>
  );
  return (
    <>
      <TableauListe
        liste={liste}
        legende="Justificatifs d'absence"
        entite={{ singulier: "justificatif", pluriel: "justificatifs" }}
        // Pendant le premier chargement, le bouton changerait de place sous le
        // doigt si la liste se révélait vide.
        commandes={liste.lecture.isPending ? null : nouveau}
        filtres={[
          {
            cle: "status",
            libelle: "État",
            options: Object.entries(ETATS_JUSTIFICATIF).map(([valeur, etat]) => ({
              valeur,
              libelle: etat.libelle,
            })),
          },
        ]}
        cle={(ligne) => ligne.id}
        colonnes={[
          {
            cle: "eleve",
            titre: "Élève",
            rendu: (ligne) => (
              <span className="flex items-center gap-3 font-semibold">
                <Initiales nom={ligne.student.display_name} taille="sm" />
                {ligne.student.display_name}
              </span>
            ),
          },
          {
            cle: "classe",
            titre: "Classe",
            rendu: (ligne) => ligne.class.display_name,
          },
          {
            cle: "dates",
            titre: "Absence",
            rendu: (ligne) => plage(ligne.start_date, ligne.end_date),
          },
          {
            cle: "motif",
            titre: "Motif",
            secondaire: true,
            mobile: "masquee",
            rendu: (ligne) => (
              <span className="line-clamp-2 max-w-xs">{ligne.reason}</span>
            ),
          },
          {
            cle: "status",
            titre: "État",
            rendu: ({ status }) => (
              <Statut
                ton={ETATS_JUSTIFICATIF[status].ton}
                icone={ETATS_JUSTIFICATIF[status].icone}
              >
                {ETATS_JUSTIFICATIF[status].libelle}
              </Statut>
            ),
          },
        ]}
        actions={(ligne) => (
          <Button
            // Ce qui attend une décision ressort ; le reste se consulte.
            variant={ligne.status === "pending" ? "secondary" : "ghost"}
            onClick={() => setOuvert(ligne)}
            aria-label={`${ligne.status === "pending" ? "Traiter" : "Voir"} le justificatif de ${ligne.student.display_name}`}
          >
            {ligne.status === "pending" ? "Traiter" : "Voir"}
          </Button>
        )}
        vide={
          <EmptyState
            title="Aucun justificatif n'a été enregistré."
            description="Enregistrez le mot ou le certificat remis par la famille, puis décidez s'il justifie l'absence."
            action={nouveau}
          />
        }
      />
      <Sheet open={depot} onOpenChange={setDepot}>
        <SheetContent
          titre="Enregistrer un justificatif"
          description="Il n'a d'effet sur les présences qu'une fois accepté."
        >
          <FormulaireDepot surFin={() => setDepot(false)} />
        </SheetContent>
      </Sheet>
      <Sheet
        open={ouvert !== null}
        onOpenChange={(reste) => {
          if (!reste) setOuvert(null);
        }}
      >
        {ouvert ? (
          <Decision
            key={ouvert.id}
            justificatif={ouvert}
            surFin={() => setOuvert(null)}
          />
        ) : null}
      </Sheet>
    </>
  );
}

const schemaDepot = z
  .object({
    student_id: choixRequis("Choisissez l'élève."),
    start_date: dateRequise("Indiquez le premier jour d'absence."),
    end_date: dateRequise("Indiquez le dernier jour d'absence."),
    reason: texteRequis("Indiquez le motif.", 1000).refine(
      (motif) => motif.length >= 3,
      "Précisez le motif en quelques mots.",
    ),
  })
  .refine(({ start_date, end_date }) => start_date <= end_date, {
    path: ["end_date"],
    message: "La fin ne peut pas précéder le début.",
  });

function FormulaireDepot({ surFin }: { surFin: () => void }) {
  const formulaire = useFormulaire({
    schema: schemaDepot,
    valeurs: { student_id: "", start_date: "", end_date: "", reason: "" },
  });
  const deposer = useEcriture<z.output<typeof schemaDepot>, Justificatif>({
    chemin: "/attendance/justifications",
    invalide: ["/attendance/justifications"],
    succes: "Justificatif enregistré. Il reste à le traiter.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={deposer.mutateAsync}
      correspondances={{ enrollment_id: "student_id" }}
    >
      <ChampRecherche<RefEleve>
        nom="student_id"
        libelle="Élève"
        invite="Nom ou matricule"
        chemin="/students"
        cleDe={(eleve) => eleve.id}
        libelleDe={(eleve) => eleve.display_name}
        detailDe={(eleve) => eleve.matricule}
      />
      <RangeeChamps>
        <ChampDate nom="start_date" libelle="Premier jour" />
        <ChampDate nom="end_date" libelle="Dernier jour" />
      </RangeeChamps>
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        aide="Lu par la direction et la famille, pas par les autres enseignants."
        maxLength={1000}
      />
      <ActionsFormulaire
        libelle="Enregistrer le justificatif"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

type Verdict = { status: "accepted" | "rejected"; note: string | null };
type Traite = Justificatif & {
  justified_records: number;
  locked_records: number;
};

function Decision({
  justificatif,
  surFin,
}: {
  justificatif: Justificatif;
  surFin: () => void;
}) {
  const [note, setNote] = React.useState("");
  const [oubli, setOubli] = React.useState(false);
  const traiter = useEcriture<Verdict, Traite>({
    chemin: `/attendance/justifications/${justificatif.id}/review`,
    invalide: ["/attendance"],
    succes: ({ status, justified_records, locked_records }) => {
      if (status === "rejected") return "Justificatif refusé.";
      const effet =
        justified_records > 0
          ? `${pluriel(justified_records, "absence justifiée", "absences justifiées")}.`
          : "Justificatif accepté.";
      return locked_records > 0
        ? `${effet} ${pluriel(locked_records, "feuille verrouillée n'a", "feuilles verrouillées n'ont")} pas changé.`
        : effet;
    },
    apresSucces: surFin,
  });
  const aTraiter = justificatif.status === "pending";
  const decider = (status: Verdict["status"]) => {
    const texte = note.trim();
    if (status === "rejected" && texte === "") {
      setOubli(true);
      document.getElementById("note-decision")?.focus();
      return;
    }
    traiter.mutate({ status, note: texte || null });
  };
  const enCours = (status: Verdict["status"]) =>
    traiter.isPending && traiter.variables?.status === status;

  return (
    <SheetContent
      titre={justificatif.student.display_name}
      description={`${justificatif.class.display_name} · ${plage(justificatif.start_date, justificatif.end_date)}`}
      pied={
        aTraiter ? (
          <>
            <Button
              variant="danger"
              loading={enCours("rejected")}
              loadingText="Refus…"
              disabled={traiter.isPending}
              onClick={() => decider("rejected")}
            >
              Refuser
            </Button>
            <Button
              loading={enCours("accepted")}
              loadingText="Acceptation…"
              disabled={traiter.isPending}
              onClick={() => decider("accepted")}
            >
              Accepter le justificatif
            </Button>
          </>
        ) : undefined
      }
    >
      <div className="flex flex-col gap-5">
        {traiter.error ? (
          <AlerteErreur
            titre={traiter.error.message}
            details={traiter.error.details}
            requestId={traiter.error.requestId}
          />
        ) : null}
        <ListeDefinitions
          elements={[
            { libelle: "Motif", valeur: justificatif.reason },
            {
              libelle: "Enregistré par",
              valeur: `${justificatif.submitted_by?.label ?? "Compte supprimé"}, ${formatDateHeure(justificatif.created_at)}`,
            },
            aTraiter
              ? {
                  libelle: "Effet si accepté",
                  valeur:
                    justificatif.unjustified_count > 0
                      ? `${pluriel(justificatif.unjustified_count, "absence sera justifiée", "absences seront justifiées")}`
                      : "Aucune absence n'est encore relevée ; celles qui le seront à ces dates seront justifiées à la validation de l'appel.",
                }
              : {
                  libelle: "Décision",
                  valeur: `${ETATS_JUSTIFICATIF[justificatif.status].libelle}${
                    justificatif.reviewed_by && justificatif.reviewed_at
                      ? ` par ${justificatif.reviewed_by.label}, ${formatDateHeure(justificatif.reviewed_at)}`
                      : ""
                  }`,
                },
            ...(justificatif.review_note
              ? [{ libelle: "Commentaire", valeur: justificatif.review_note }]
              : []),
          ]}
        />
        {aTraiter ? (
          <FormField
            id="note-decision"
            label="Commentaire"
            help="Obligatoire pour un refus."
            optional
            error={oubli ? "Indiquez pourquoi le justificatif est refusé." : undefined}
          >
            <Textarea
              rows={3}
              maxLength={500}
              value={note}
              onChange={(evenement) => {
                setNote(evenement.target.value);
                setOubli(false);
              }}
            />
          </FormField>
        ) : null}
      </div>
    </SheetContent>
  );
}
