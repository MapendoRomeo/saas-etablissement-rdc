"use client";

/** Factures de l'année et soldes par élève (US-13-02, US-13-07). */

import * as React from "react";
import { FilePlus2 } from "lucide-react";
import Link from "next/link";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { formatDate, formatMontant } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import {
  EtatFacture,
  MontantsParDevise,
  STATUTS_FACTURE,
  dateOuTiret,
} from "@/features/finance/affichage";
import { useClasses } from "@/features/finance/referentiels";
import type {
  Facture,
  PageFactures,
  SoldeEleve,
} from "@/features/finance/types";

const EN_RETARD = {
  cle: "overdue",
  libelle: "Échéances",
  options: [{ valeur: "true", libelle: "en retard" }],
};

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
}: {
  anneeId: string | undefined;
  classes: { valeur: string; libelle: string }[];
  facturer: React.ReactNode;
}) {
  const liste = useListe<Facture>(anneeId ? "/finance/invoices" : null, {
    filtres: ["status", "class_id", "overdue"],
    parametres: { year_id: anneeId },
  });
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
        cle={(facture) => facture.id}
        href={(facture) => `/finances/factures/${facture.id}`}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            rendu: (facture) => (
              <NomEleve nom={facture.student.display_name} />
            ),
          },
          {
            cle: "number",
            titre: "Numéro",
            rendu: (facture) => facture.number ?? "Sans numéro",
          },
          {
            cle: "class",
            titre: "Classe",
            secondaire: true,
            rendu: (facture) => facture.class.display_name,
          },
          {
            cle: "due",
            titre: "Prochaine échéance",
            mobile: "masquee",
            // Sur deux lignes, l'en-tête laisse la place aux montants à 1024 px.
            className: "whitespace-normal",
            rendu: (facture) => dateOuTiret(facture.next_due_date),
          },
          {
            cle: "total",
            titre: "Total",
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
        vide={
          <EmptyState
            title="Aucune facture pour cette année."
            description="Facturez une classe entière en une fois, à partir de la grille des frais."
            action={facturer}
          />
        }
      />
    </div>
  );
}

function OngletSoldes({
  anneeId,
  classes,
}: {
  anneeId: string | undefined;
  classes: { valeur: string; libelle: string }[];
}) {
  const liste = useListe<SoldeEleve>(anneeId ? "/finance/balances" : null, {
    filtres: ["class_id", "overdue"],
    parametres: { year_id: anneeId },
  });
  const montants = (
    solde: SoldeEleve,
    champ: "balance_minor" | "overdue_minor",
  ) =>
    solde.currency_totals.map((total) => ({
      currency: total.currency,
      montant: total[champ],
    }));
  return (
    <TableauListe
      liste={liste}
      legende="Élèves dont un solde reste à payer"
      entite={{ singulier: "élève", pluriel: "élèves" }}
      recherche="Rechercher un élève"
      filtres={[
        { cle: "class_id", libelle: "Classe", options: classes },
        EN_RETARD,
      ]}
      cle={(solde) => solde.student.id}
      href={(solde) =>
        `/finances/factures?q=${encodeURIComponent(solde.student.matricule)}`
      }
      colonnes={[
        {
          cle: "student",
          titre: "Élève",
          rendu: (solde) => <NomEleve nom={solde.student.display_name} />,
        },
        {
          cle: "matricule",
          titre: "Matricule",
          mobile: "precision",
          rendu: (solde) => solde.student.matricule,
        },
        {
          cle: "class",
          titre: "Classe",
          rendu: (solde) => solde.class?.display_name ?? "Sans classe",
        },
        {
          cle: "oldest",
          titre: "En retard depuis",
          mobile: "precision",
          rendu: (solde) =>
            solde.oldest_due_date ? formatDate(solde.oldest_due_date) : "—",
        },
        {
          cle: "overdue",
          titre: "En retard",
          alignement: "droite",
          mobile: "precision",
          rendu: (solde) => (
            <MontantsParDevise
              montants={montants(solde, "overdue_minor")}
              vide="—"
            />
          ),
        },
        {
          cle: "balance",
          titre: "Reste à payer",
          alignement: "droite",
          mobile: "valeur",
          rendu: (solde) => (
            <MontantsParDevise montants={montants(solde, "balance_minor")} />
          ),
        },
      ]}
      vide={
        <EmptyState
          title="Aucun solde à payer."
          description="Toutes les factures émises cette année sont réglées, ou aucune n'est encore émise."
        />
      }
    />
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
              />
            ),
          },
          {
            cle: "soldes",
            libelle: "Soldes par élève",
            contenu: <OngletSoldes anneeId={annee?.id} classes={classes} />,
          },
        ]}
      />
    </CorpsPage>
  );
}
