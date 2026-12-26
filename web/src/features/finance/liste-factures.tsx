"use client";

/** Factures de l'année et impayés par élève (US-13-02, US-13-07). */

import * as React from "react";
import { FilePlus2, Send } from "lucide-react";
import Link from "next/link";
import { BarreActions } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { useEcriture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import {
  EtatFacture,
  STATUTS_FACTURE,
  dateOuTiret,
  pluriel,
} from "@/features/finance/affichage";
import { EN_RETARD, OngletImpayes } from "@/features/finance/impayes";
import { useClasses } from "@/features/finance/referentiels";
import {
  CaseLigne,
  ChoisirLaPage,
  useSelection,
} from "@/features/finance/selection";
import type { Facture, PageFactures } from "@/features/finance/types";

/** Pastille et nom ; sous 768 px, le nom seul : la ligne est déjà étroite. */
function NomEleve({ nom }: { nom: string }) {
  return (
    <span className="inline-flex items-center gap-3">
      <Initiales nom={nom} taille="sm" className="max-md:hidden" />
      {nom}
    </span>
  );
}

function ResumeTotaux({ page }: { page: PageFactures | undefined }) {
  const dus = page?.totals.filter((total) => total.balance_minor > 0) ?? [];
  if (dus.length === 0) return null;
  return (
    <p className="text-headline text-texte-2 tabular">
      Reste à encaisser :{" "}
      {dus.map((total, index) => (
        <React.Fragment key={total.currency}>
          {index > 0 ? " · " : ""}
          <span className="font-semibold text-texte-1">
            {formatMontant(total.balance_minor, total.currency)}
          </span>
          {total.overdue_minor > 0
            ? `, dont ${formatMontant(total.overdue_minor, total.currency)} en retard`
            : ""}
        </React.Fragment>
      ))}
    </p>
  );
}

function OngletFactures({
  anneeId,
  classes,
  facturer,
  lectureSeule,
}: {
  anneeId: string | undefined;
  classes: { valeur: string; libelle: string }[];
  facturer: React.ReactNode;
  lectureSeule: boolean;
}) {
  const { peut } = usePermissions();
  const liste = useListe<Facture>(anneeId ? "/finance/invoices" : null, {
    filtres: ["status", "class_id", "overdue"],
    parametres: { year_id: anneeId },
  });
  const selection = useSelection(
    JSON.stringify([anneeId, liste.valeurs, liste.q]),
  );
  const [confirmation, setConfirmation] = React.useState(false);
  const emettre = useEcriture<void, { issued_count: number }>({
    chemin: "/finance/invoices/batch/issue",
    corps: () => ({ invoice_ids: [...selection.choisis] }),
    invalide: ["/finance/invoices", "/finance/balances", "/finance/discounts"],
    succes: ({ issued_count }) =>
      `${pluriel(issued_count, "facture émise", "factures émises")}. Les familles sont prévenues.`,
    apresSucces: () => {
      setConfirmation(false);
      selection.vider();
    },
  });
  const brouillons = (liste.lecture.data?.items ?? []).filter(
    (facture) => facture.status === "draft",
  );
  const emettable = peut("invoice.update") && !lectureSeule;
  const nombre = selection.choisis.size;
  return (
    <div className="flex flex-col gap-4">
      <ResumeTotaux page={liste.lecture.data as PageFactures | undefined} />
      <TableauListe
        liste={liste}
        legende="Factures de l'année"
        entite={{ singulier: "facture", pluriel: "factures" }}
        recherche="Élève, matricule ou numéro"
        filtres={[
          {
            cle: "status",
            libelle: "État",
            options: Object.entries(STATUTS_FACTURE).map(
              ([valeur, libelle]) => ({ valeur, libelle }),
            ),
          },
          { cle: "class_id", libelle: "Classe", options: classes },
          EN_RETARD,
        ]}
        commandes={
          emettable && brouillons.length > 0 ? (
            <ChoisirLaPage
              selection={selection}
              ids={brouillons.map(({ id }) => id)}
              libelle="Choisir les brouillons de la page"
            />
          ) : undefined
        }
        cle={(facture) => facture.id}
        href={(facture) => `/finances/factures/${facture.id}`}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            triable: true,
            rendu: (facture) => (
              <NomEleve nom={facture.student.display_name} />
            ),
          },
          {
            cle: "number",
            titre: "Numéro",
            triable: true,
            rendu: (facture) => facture.number ?? "Sans numéro",
          },
          {
            cle: "class",
            titre: "Classe",
            triable: true,
            secondaire: true,
            rendu: (facture) => facture.class.display_name,
          },
          {
            cle: "due",
            titre: "Prochaine échéance",
            triable: true,
            mobile: "masquee",
            // Sur deux lignes, l'en-tête laisse la place aux montants à 1024 px.
            className: "whitespace-normal",
            rendu: (facture) => dateOuTiret(facture.next_due_date),
          },
          {
            cle: "total",
            titre: "Total",
            triable: true,
            alignement: "droite",
            mobile: "masquee",
            // Sans l'avoir, le total ne s'expliquerait plus par le payé et le reste.
            rendu: (facture) => (
              <span className="flex flex-col items-end">
                {formatMontant(facture.total_minor, facture.currency)}
                {facture.credited_minor ? (
                  <span className="text-caption text-texte-2">
                    avoir {formatMontant(-facture.credited_minor, facture.currency)}
                  </span>
                ) : null}
              </span>
            ),
          },
          {
            cle: "balance",
            titre: "Reste",
            triable: true,
            alignement: "droite",
            mobile: "valeur",
            rendu: (facture) =>
              facture.status === "void"
                ? "—"
                : formatMontant(facture.balance_minor, facture.currency),
          },
          {
            cle: "status",
            titre: "État",
            mobile: "valeur",
            rendu: (facture) => <EtatFacture facture={facture} />,
          },
        ]}
        actions={
          emettable && brouillons.length > 0
            ? (facture) =>
                facture.status === "draft" ? (
                  <CaseLigne
                    selection={selection}
                    id={facture.id}
                    libelle={`Choisir le brouillon de ${facture.student.display_name}`}
                  />
                ) : null
            : undefined
        }
        vide={
          <EmptyState
            title="Aucune facture pour cette année."
            description="Facturez une classe entière en une fois, à partir de la grille des frais."
            action={facturer}
          />
        }
      />
      {emettable && nombre > 0 ? (
        <BarreActions
          resume={pluriel(nombre, "brouillon choisi", "brouillons choisis")}
        >
          <Button variant="secondary" onClick={selection.vider}>
            Ne rien choisir
          </Button>
          <Button
            onClick={() => {
              emettre.reset();
              setConfirmation(true);
            }}
          >
            <Send aria-hidden="true" className="size-4.5" />
            {`Émettre ${pluriel(nombre, "facture")}`}
          </Button>
        </BarreActions>
      ) : null}
      <ConfirmDialog
        open={confirmation}
        onOpenChange={setConfirmation}
        title={`Émettre ${pluriel(nombre, "facture")} ?`}
        description={
          <p>
            Chaque facture recevra un numéro définitif et les familles seront
            prévenues. Une facture émise ne se modifie plus : une erreur se
            corrige par un avoir.
          </p>
        }
        confirmLabel={`Émettre ${pluriel(nombre, "facture")}`}
        loading={emettre.isPending}
        loadingLabel="Émission…"
        error={emettre.error?.message}
        onConfirm={() => emettre.mutate()}
      />
    </div>
  );
}

export function EcranFactures() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const { options: classes } = useClasses(annee?.id);
  const facturer = (variante: "primary" | "secondary") =>
    peut("invoice.create") && !lectureSeule && annee ? (
      <Button asChild variant={variante}>
        <Link href="/finances/factures/facturer">
          <FilePlus2 aria-hidden="true" className="size-4.5" />
          Facturer des frais
        </Link>
      </Button>
    ) : null;
  return (
    <CorpsPage>
      <EntetePage titre="Factures" precision={annee?.name} actions={facturer("primary")} />
      <Onglets
        libelle="Vues des factures"
        parametre="vue"
        onglets={[
          {
            cle: "factures",
            libelle: "Factures",
            contenu: (
              <OngletFactures
                anneeId={annee?.id}
                classes={classes}
                facturer={facturer("secondary")}
                lectureSeule={lectureSeule}
              />
            ),
          },
          {
            cle: "soldes",
            libelle: "Impayés",
            contenu: <OngletImpayes anneeId={annee?.id} classes={classes} />,
          },
        ]}
      />
    </CorpsPage>
  );
}
