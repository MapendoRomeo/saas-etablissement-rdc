"use client";

/** Rubriques des contrats, employé par employé : primes, retenues, éléments
 * ponctuels d'un mois. */

import * as React from "react";
import { CalendarX, FileText, Plus, Trash2 } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateOptionnelle,
  dateRequise,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { MontantPaie, NATURES } from "@/features/paie/affichage";
import {
  ChampPiece,
  PieceOuverte,
  pieceOptionnelle,
} from "@/features/paie/piece";
import {
  champsValeur,
  motifExige,
  texteCalcul,
} from "@/features/paie/rubriques";
import type {
  EmployePaye,
  Rubrique,
  RubriqueContrat,
} from "@/features/paie/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enUniteMineure,
  formatDate,
  type Currency,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";

const schemaRattachement = z.object({
  component_id: choixRequis("Choisissez la rubrique."),
  percentage: champsValeur.percentage,
  amount: champsValeur.amount,
  effective_from: dateRequise("Indiquez la date de début."),
  effective_to: dateOptionnelle(),
  reason: texteOptionnel(300),
  document_id: pieceOptionnelle(),
  replace_current: z.boolean(),
});

function FormulaireRattachement({
  contrat,
  nom,
  devise,
  rubriques,
  surFermeture,
}: {
  contrat: string;
  /** L'employé, pour nommer la pièce jointe. */
  nom: string;
  devise: Currency;
  rubriques: Rubrique[];
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaRattachement,
    valeurs: {
      component_id: "",
      percentage: "",
      amount: "",
      effective_from: `${aujourdhui().slice(0, 7)}-01`,
      effective_to: "",
      reason: "",
      document_id: "",
      replace_current: false,
    },
  });
  const choisie = rubriques.find(
    ({ id }) => id === formulaire.watch("component_id"),
  );
  const fixe = choisie?.calculation_type === "fixed";
  const rattacher = useEcriture<
    z.output<typeof schemaRattachement>,
    RubriqueContrat
  >({
    chemin: `/payroll/contracts/${contrat}/components`,
    corps: ({ percentage, amount, ...saisie }) => ({
      ...saisie,
      percentage: fixe ? null : percentage,
      amount_minor: fixe ? enUniteMineure(amount, devise) : null,
    }),
    invalide: ["/payroll"],
    succes: "Rubrique ajoutée au contrat.",
    apresSucces: surFermeture,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        const manque = choisie && motifExige(choisie.kind, saisie.reason);
        if (manque) {
          formulaire.setError("reason", { message: manque });
          return;
        }
        await rattacher.mutateAsync(saisie);
      }}
      correspondances={{ amount_minor: "amount" }}
    >
      <ChampChoix
        nom="component_id"
        libelle="Rubrique"
        aide={choisie ? NATURES[choisie.kind] : undefined}
        options={rubriques.map(({ id, name }) => ({
          valeur: id,
          libelle: name,
        }))}
      />
      {choisie ? (
        fixe ? (
          <ChampTexte
            nom="amount"
            libelle={`Montant en ${devise}`}
            inputMode="decimal"
            facultatif={choisie.default_amount_minor !== null}
            aide={
              choisie.default_amount_minor !== null
                ? "Laissez vide pour reprendre le montant habituel."
                : undefined
            }
          />
        ) : (
          <ChampTexte
            nom="percentage"
            libelle="Pourcentage"
            inputMode="decimal"
            facultatif={choisie.default_percentage !== null}
            aide={
              choisie.default_percentage !== null
                ? "Laissez vide pour reprendre le pourcentage habituel."
                : undefined
            }
          />
        )
      ) : null}
      <RangeeChamps>
        <ChampDate nom="effective_from" libelle="Du" />
        <ChampDate
          nom="effective_to"
          libelle="Au"
          facultatif
          aide="Pour un seul mois, indiquez son dernier jour."
        />
      </RangeeChamps>
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide="Il figure sur la fiche de paie."
        // Une contribution de l'employeur ne touche pas le net.
        facultatif={choisie?.kind === "employer_contribution"}
        maxLength={300}
      />
      <ChampPiece
        aide="Décision ou justificatif. Seules les personnes qui voient les salaires l'ouvrent."
        rangement={{
          type: "contract",
          id: contrat,
          titre: `${choisie?.name ?? "Rubrique de paie"}, ${nom}`,
        }}
        recherche={{ owner_type: "contract", owner_id: contrat }}
      />
      <ChampCase
        nom="replace_current"
        libelle="Remplacer la valeur en cours"
        aide="La valeur précédente de cette rubrique se termine la veille."
      />
      <ActionsFormulaire
        libelle="Ajouter au contrat"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

const schemaFin = z.object({
  effective_to: dateRequise("Indiquez le dernier jour d'application."),
});

function DialogueFin({
  contrat,
  rubrique,
  surFermeture,
}: {
  contrat: string;
  rubrique: RubriqueContrat;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaFin,
    valeurs: { effective_to: "" },
  });
  const terminer = useEcriture<z.output<typeof schemaFin>, RubriqueContrat>({
    chemin: `/payroll/contracts/${contrat}/components/${rubrique.id}/end`,
    invalide: ["/payroll"],
    succes: "Date de fin enregistrée.",
    apresSucces: surFermeture,
  });
  return (
    <Dialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Terminer « {rubrique.component.name} »</DialogTitle>
          <DialogDescription>
            La rubrique ne s&apos;applique plus après cette date. Les paies déjà
            versées ne changent pas.
          </DialogDescription>
        </DialogHeader>
        <Formulaire formulaire={formulaire} surEnvoi={terminer.mutateAsync}>
          <ChampDate
            nom="effective_to"
            libelle="Dernier jour"
            min={rubrique.effective_from}
          />
          <ActionsFormulaire
            libelle="Terminer la rubrique"
            surAnnulation={surFermeture}
          />
        </Formulaire>
      </DialogContent>
    </Dialog>
  );
}

function ListeRattachements({
  contrat,
  rubriques,
  modifiable,
}: {
  contrat: string;
  rubriques: RubriqueContrat[];
  modifiable: boolean;
}) {
  const [aTerminer, setATerminer] = React.useState<RubriqueContrat | null>(null);
  const [aRetirer, setARetirer] = React.useState<RubriqueContrat | null>(null);
  const [piece, setPiece] = React.useState<string | null>(null);
  const fermerPiece = React.useCallback(() => setPiece(null), []);
  const { souscrit } = usePermissions();
  const retirer = useEcriture<RubriqueContrat>({
    methode: "DELETE",
    chemin: ({ id }) => `/payroll/contracts/${contrat}/components/${id}`,
    corps: () => undefined,
    invalide: ["/payroll"],
    succes: "Rubrique retirée du contrat.",
    apresSucces: () => setARetirer(null),
  });
  return (
    <>
      <ul className="flex flex-col">
        {rubriques.map((rubrique) => (
          <li
            key={rubrique.id}
            className="flex items-start gap-3 border-b border-separateur py-2.5 text-small last:border-b-0"
          >
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <p className={rubrique.current ? "font-medium" : "text-texte-2"}>
                {rubrique.component.name}
              </p>
              <p className="text-texte-2">
                {NATURES[rubrique.component.kind]} ·{" "}
                {texteCalcul({
                  ...rubrique.component,
                  taux: rubrique.percentage,
                  montant: rubrique.amount_minor,
                  devise: rubrique.currency,
                })}
              </p>
              <p className="text-caption text-texte-2">
                Du {formatDate(rubrique.effective_from)}
                {rubrique.effective_to
                  ? ` au ${formatDate(rubrique.effective_to)}`
                  : ", sans date de fin"}
                {rubrique.reason ? ` · ${rubrique.reason}` : ""}
              </p>
            </div>
            {rubrique.document_id && souscrit("documents") ? (
              <Button
                variant="ghost"
                size="icone"
                aria-label={`Ouvrir la pièce de ${rubrique.component.name}`}
                onClick={() => setPiece(rubrique.document_id)}
              >
                <FileText aria-hidden="true" className="size-4.5" />
              </Button>
            ) : null}
            {modifiable ? (
              <MenuActions
                libelle={`Actions sur ${rubrique.component.name}`}
                actions={[
                  rubrique.effective_to === null && {
                    libelle: "Fixer une date de fin…",
                    icone: CalendarX,
                    surChoix: () => setATerminer(rubrique),
                  },
                  !rubrique.used && {
                    libelle: "Retirer du contrat…",
                    icone: Trash2,
                    destructive: true,
                    surChoix: () => setARetirer(rubrique),
                  },
                ]}
              />
            ) : null}
          </li>
        ))}
      </ul>
      {piece ? <PieceOuverte id={piece} surFermeture={fermerPiece} /> : null}
      {aTerminer ? (
        <DialogueFin
          contrat={contrat}
          rubrique={aTerminer}
          surFermeture={() => setATerminer(null)}
        />
      ) : null}
      <ConfirmDialog
        open={aRetirer !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setARetirer(null);
        }}
        title={`Retirer « ${aRetirer?.component.name ?? ""} » du contrat`}
        description="Cette rubrique n'a servi à aucune paie approuvée : elle disparaît du contrat."
        confirmLabel="Retirer la rubrique"
        loadingLabel="Retrait…"
        variant="destructive"
        loading={retirer.isPending}
        error={retirer.error?.message}
        onConfirm={() => {
          if (aRetirer) retirer.mutate(aRetirer);
        }}
      />
    </>
  );
}

function RubriquesDuContrat({
  employe,
}: {
  employe: EmployePaye & { contract: NonNullable<EmployePaye["contract"]> };
}) {
  const { peut } = usePermissions();
  const modifiable = peut("salary.manage");
  const [ajout, setAjout] = React.useState(false);
  const { contract: contrat } = employe;
  const rattachees = useLecture<{ items: RubriqueContrat[] }>(
    `/payroll/contracts/${contrat.id}/components`,
  );
  const catalogue = useLecture<{ items: Rubrique[] }>(
    ajout ? "/payroll/components" : null,
  );
  // Une rubrique à l'unité se compte chaque mois, avec les absences et heures.
  const rattachable = ({ active, calculation_type }: Rubrique) =>
    active && calculation_type !== "per_unit";
  if (ajout) {
    return (
      <EtatLecture
        lecture={catalogue}
        titreErreur="Les rubriques n'ont pas pu être chargées."
        estVide={({ items }) => !items.some(rattachable)}
        vide={
          <EmptyState
            title="Aucune rubrique active."
            description="Ajoutez d'abord une rubrique dans le premier onglet."
            action={
              <Button variant="secondary" onClick={() => setAjout(false)}>
                Revenir
              </Button>
            }
          />
        }
      >
        {({ items }) => (
          <FormulaireRattachement
            contrat={contrat.id}
            nom={employe.display_name}
            devise={contrat.currency}
            rubriques={items.filter(rattachable)}
            surFermeture={() => setAjout(false)}
          />
        )}
      </EtatLecture>
    );
  }
  return (
    <div className="flex flex-col gap-4">
      <p className="text-small text-texte-2">
        Salaire mensuel{" "}
        <span className="font-semibold text-texte-1">
          <MontantPaie
            valeur={contrat.salary_minor}
            devise={contrat.currency}
          />
        </span>
        , contrat depuis le {formatDate(contrat.start_date)}
        {contrat.end_date ? ` jusqu'au ${formatDate(contrat.end_date)}` : ""}.
      </p>
      <EtatLecture
        lecture={rattachees}
        titreErreur="Les rubriques du contrat n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucune rubrique sur ce contrat."
            description="La paie verse le salaire de base seul."
          />
        }
      >
        {({ items }) => (
          <ListeRattachements
            contrat={contrat.id}
            rubriques={items}
            modifiable={modifiable}
          />
        )}
      </EtatLecture>
      {modifiable ? (
        <Button className="self-start" onClick={() => setAjout(true)}>
          <Plus aria-hidden="true" className="size-4.5" />
          Ajouter une prime ou une retenue
        </Button>
      ) : null}
    </div>
  );
}

function aUnContrat(
  employe: EmployePaye | null,
): employe is EmployePaye & { contract: NonNullable<EmployePaye["contract"]> } {
  return employe?.contract != null;
}

export function OngletEmployes() {
  const { peut } = usePermissions();
  const consulte = peut("salary.read");
  const liste = useListe<EmployePaye>("/payroll/employees");
  const [ouvert, setOuvert] = React.useState<EmployePaye | null>(null);
  return (
    <>
      <TableauListe
        liste={liste}
        legende="Employés et rubriques de leur contrat"
        entite={{ singulier: "employé", pluriel: "employés" }}
        recherche="Rechercher un employé"
        cle={(employe) => employe.id}
        colonnes={[
          {
            cle: "name",
            titre: "Employé",
            triable: true,
            rendu: (e) => (
              <span className="flex items-center gap-3">
                <Initiales nom={e.display_name} />
                <span className="font-semibold">{e.display_name}</span>
              </span>
            ),
          },
          {
            cle: "function",
            titre: "Fonction",
            triable: true,
            secondaire: true,
            rendu: (e) => e.function_title,
          },
          {
            cle: "salary",
            titre: "Salaire mensuel",
            // Trier par un salaire masqué n'aurait aucun effet.
            triable: consulte,
            alignement: "droite",
            mobile: "valeur",
            rendu: (e) =>
              e.contract ? (
                <MontantPaie
                  valeur={e.contract.salary_minor}
                  devise={e.contract.currency}
                />
              ) : (
                <span className="text-texte-3">Sans contrat actif</span>
              ),
          },
          {
            cle: "components",
            titre: "Rubriques",
            alignement: "droite",
            mobile: "precision",
            rendu: (e) => (e.contract ? e.components_count : null),
          },
          {
            cle: "advances",
            titre: "Avances dues",
            alignement: "droite",
            mobile: "precision",
            rendu: (e) =>
              e.contract && e.advances_remaining_minor ? (
                <MontantPaie
                  valeur={e.advances_remaining_minor}
                  devise={e.contract.currency}
                />
              ) : null,
          },
        ]}
        actions={
          consulte
            ? (employe) =>
                employe.contract ? (
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => setOuvert(employe)}
                    aria-label={`Rubriques de ${employe.display_name}`}
                  >
                    Ouvrir
                  </Button>
                ) : null
            : undefined
        }
        vide={
          <EmptyState
            title="Aucun employé n'est encore enregistré."
            description="Ajoutez le personnel et ses contrats pour préparer une paie."
          />
        }
      />
      <Sheet
        open={ouvert !== null}
        onOpenChange={(prochain) => {
          if (!prochain) setOuvert(null);
        }}
      >
        <SheetContent
          titre={ouvert?.display_name ?? ""}
          description={
            ouvert
              ? `${ouvert.employee_number} · ${ouvert.function_title}`
              : undefined
          }
        >
          {aUnContrat(ouvert) ? <RubriquesDuContrat employe={ouvert} /> : null}
        </SheetContent>
      </Sheet>
    </>
  );
}
