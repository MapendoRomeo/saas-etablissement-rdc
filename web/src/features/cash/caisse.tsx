"use client";

/** Caisses du jour : ouverture, situation, clôture et historique (US-13-09). */

import * as React from "react";
import Link from "next/link";
import { useWatch } from "react-hook-form";
import { LockKeyhole, TriangleAlert } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampMontant,
  ChampZoneTexte,
  Formulaire,
  montantRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  formatDate,
  formatDateHeure,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import { nomsCaissiers } from "@/features/cash/affichage";
import type { Caisse, SessionCaisse } from "@/features/cash/types";
import {
  MontantGeant,
  NOM_DEVISE,
  aplatDevise,
} from "@/features/finance/montants";

export function EcranCaisse() {
  const caisses = useLecture<{ items: Caisse[] }>("/finance/cash-registers", {
    parametres: { active: true },
    fraicheur: 0,
  });
  const sessions = useLecture<{ items: SessionCaisse[] }>(
    "/finance/cash-sessions/current",
    { fraicheur: 0 },
  );
  const { peut } = usePermissions();
  return (
    <CorpsPage>
      <EntetePage titre="Caisse" contexte={formatDate(aujourdhui())} />
      <EtatLecture
        lecture={caisses}
        titreErreur="Les caisses n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucune caisse n'est configurée."
            description="Créez une caisse par devise pour encaisser des espèces."
            action={
              peut("fee.manage") ? (
                <Button asChild variant="secondary">
                  <Link href="/configuration/finances?onglet=encaissement">
                    Créer une caisse
                  </Link>
                </Button>
              ) : undefined
            }
          />
        }
      >
        {({ items }) => (
          <EtatLecture
            lecture={sessions}
            titreErreur="La situation des caisses n'a pas pu être chargée."
          >
            {(ouvertes) => {
              const sessionDe = (caisse: Caisse) =>
                ouvertes.items.find((s) => s.register.id === caisse.id);
              const enService = items.filter(sessionDe);
              const fermees = items.filter((caisse) => !sessionDe(caisse));
              return (
                <div className="flex flex-col gap-9">
                  {enService.length > 0 ? (
                    <div className="grid items-stretch gap-3 lg:grid-cols-[repeat(auto-fit,minmax(24rem,1fr))]">
                      {enService.map((caisse) => (
                        <CaisseOuverte
                          key={caisse.id}
                          caisse={caisse}
                          session={sessionDe(caisse)!}
                        />
                      ))}
                    </div>
                  ) : null}
                  {fermees.length > 0 ? (
                    <ul aria-label="Caisses fermées" className="flex flex-col">
                      {fermees.map((caisse) => (
                        <CaisseFermee key={caisse.id} caisse={caisse} />
                      ))}
                    </ul>
                  ) : null}
                  <Historique caisses={items} />
                </div>
              );
            }}
          </EtatLecture>
        )}
      </EtatLecture>
    </CorpsPage>
  );
}

/** Une caisse ouverte : les espèces qu'elle doit contenir, en grand. */
function CaisseOuverte({
  caisse,
  session,
}: {
  caisse: Caisse;
  session: SessionCaisse;
}) {
  const { peut } = usePermissions();
  const id = React.useId();
  const montant = (mineur: number) => formatMontant(mineur, session.currency);
  const sorties =
    session.cash_refunds_minor +
    session.cash_expenses_minor -
    session.cash_expense_returns_minor;
  return (
    <section
      aria-labelledby={id}
      className={cn(
        "flex min-w-0 flex-col gap-6 rounded-xl p-6 md:p-8",
        aplatDevise(session.currency),
      )}
    >
      <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-3">
        <div className="flex min-w-0 flex-col gap-0.5">
          <h2 id={id} className="text-title font-semibold">
            {caisse.name}
          </h2>
          <p className="text-caption">
            Ouverte le {formatDateHeure(session.opened_at)}
            {session.cashier?.label ? ` par ${session.cashier.label}` : ""}
          </p>
        </div>
        {peut("payment.create") ? (
          <FeuilleCaisse caisse={caisse} session={session} />
        ) : null}
      </div>
      {jourLocal(session.opened_at) !== aujourdhui() ? (
        <p className="flex items-start gap-2 rounded-md bg-alerte-fond px-3.5 py-2.5 text-small text-alerte">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span>
            Cette caisse est restée ouverte depuis un jour précédent. Comptez-la
            et clôturez-la avant de reprendre les encaissements.
          </span>
        </p>
      ) : null}
      <div className="flex flex-col gap-2.5">
        <span className="text-small font-semibold">
          Espèces attendues en {NOM_DEVISE[session.currency]}
        </span>
        <MontantGeant
          mineur={session.expected_balance_minor}
          devise={session.currency}
        />
      </div>
      {/* L'attendu s'explique : ce qu'il y avait, ce qui est entré, ce qui est sorti. */}
      <dl className="mt-auto grid grid-cols-3 gap-x-4 text-small">
        {[
          ["À l'ouverture", session.opening_balance_minor, ""],
          ["Encaissées", session.cash_payments_minor, "+ "],
          ["Sorties", sorties, "− "],
        ].map(([libelle, mineur, signe]) => (
          <div key={libelle} className="flex min-w-0 flex-col">
            <dt className="text-caption">{libelle}</dt>
            <dd className="font-semibold tabular">
              {signe}
              {montant(Number(mineur))}
            </dd>
          </div>
        ))}
      </dl>
      <ParMode session={session} />
    </section>
  );
}

function CaisseFermee({ caisse }: { caisse: Caisse }) {
  const { peut } = usePermissions();
  const reservee =
    peut("payment.create") && !caisse.can_open && caisse.cashiers.length > 0;
  const configure = peut("fee.manage");
  return (
    <li className="flex min-h-16 flex-wrap items-center gap-x-3.5 gap-y-2 border-b border-separateur py-3 last:border-b-0">
      <span
        aria-hidden="true"
        className="relative inline-flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-md bg-structure text-texte-2"
      >
        <span className="hachure absolute inset-0 opacity-20" />
        <LockKeyhole strokeWidth={1.75} className="relative size-4.5" />
      </span>
      <div className="flex min-w-0 flex-1 basis-48 flex-col">
        <h2 className="text-headline font-semibold">{caisse.name}</h2>
        <p className="text-caption text-texte-2">
          Fermée
          {caisse.last_closing_balance_minor === null
            ? ""
            : ` · ${formatMontant(caisse.last_closing_balance_minor, caisse.currency)} à la dernière clôture`}
        </p>
        {reservee ? (
          <p className="text-caption break-words text-texte-2">
            Réservée à {nomsCaissiers(caisse.cashiers)}.
            {configure
              ? null
              : " Pour l'ouvrir, adressez-vous à la personne qui configure les caisses."}
          </p>
        ) : null}
      </div>
      <FeuilleCaisse
        caisse={caisse}
        session={undefined}
        permise={caisse.can_open}
      />
      {reservee && configure ? (
        <Button asChild variant="ghost">
          <Link href="/configuration/finances?onglet=encaissement">
            Modifier les caissiers
          </Link>
        </Button>
      ) : null}
    </li>
  );
}

/** Ouvrir ou clôturer : le bouton et son panneau. */
function FeuilleCaisse({
  caisse,
  session,
  permise = true,
}: {
  caisse: Caisse;
  session: SessionCaisse | undefined;
  /**
   * Faux : pas de bouton. Le panneau d'une caisse réservée pendant la saisie
   * reste ouvert, le temps de lire le refus.
   */
  permise?: boolean;
}) {
  const [feuille, setFeuille] = React.useState(false);
  return (
    <>
      {permise ? (
        <Button
          variant="secondary"
          className={session && "bg-fond hover:bg-fond active:bg-fond"}
          onClick={() => setFeuille(true)}
        >
          {session ? "Clôturer la caisse" : "Ouvrir la caisse"}
        </Button>
      ) : null}
      <Sheet open={feuille} onOpenChange={setFeuille}>
        <SheetContent
          titre={session ? `Clôturer « ${caisse.name} »` : `Ouvrir « ${caisse.name} »`}
          description={
            session
              ? "Comptez les espèces avant de saisir le montant."
              : `Fonds de caisse en ${caisse.currency} au début de la journée.`
          }
        >
          {session ? (
            <Cloture session={session} surFin={() => setFeuille(false)} />
          ) : (
            <Ouverture caisse={caisse} surFin={() => setFeuille(false)} />
          )}
        </SheetContent>
      </Sheet>
    </>
  );
}

function jourLocal(horodatage: string): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kinshasa" }).format(
    new Date(horodatage),
  );
}

/** Tous les modes, espèces comprises : seules les espèces sont dans la caisse. */
function ParMode({ session }: { session: SessionCaisse }) {
  if (session.by_method.length === 0) {
    return (
      <p className="text-small">Aucun encaissement depuis l&apos;ouverture.</p>
    );
  }
  return (
    <ul
      aria-label={`Encaissements par mode, ${session.register.name}`}
      className="flex flex-wrap gap-2"
    >
      {session.by_method.map((ligne) => (
        <li
          key={ligne.method.id}
          className="inline-flex min-h-9 items-center gap-1.5 rounded-full bg-fond px-3.5 text-small text-texte-1 tabular"
        >
          {ligne.method.name}
          <span className="font-semibold">
            {formatMontant(ligne.amount_minor, session.currency)}
          </span>
          <span className="text-caption text-texte-2">
            {ligne.count} paiement{ligne.count > 1 ? "s" : ""}
          </span>
        </li>
      ))}
    </ul>
  );
}

/** Le franc n'a pas de centimes : le dire évite de chercher l'erreur. */
const messageCompte = (devise: Currency) =>
  devise === "CDF"
    ? "Indiquez le montant compté en francs, sans centimes, ou 0."
    : "Indiquez le montant compté, ou 0.";

function Ouverture({ caisse, surFin }: { caisse: Caisse; surFin: () => void }) {
  const schema = z.object({
    opening_balance_minor: montantRequis(caisse.currency, {
      zero: true,
      message: messageCompte(caisse.currency),
    }),
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      opening_balance_minor:
        caisse.last_closing_balance_minor === null
          ? ""
          : enSaisie(caisse.last_closing_balance_minor, caisse.currency),
    },
  });
  const ouvrir = useEcriture<z.output<typeof schema>, SessionCaisse>({
    chemin: "/finance/cash-sessions/open",
    corps: (saisie) => ({ cash_register_id: caisse.id, ...saisie }),
    invalide: ["/finance"],
    succes: "Caisse ouverte.",
    apresSucces: surFin,
  });
  const invalider = useInvalider();
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) =>
        ouvrir.mutateAsync(saisie, {
          // Réservée à d'autres depuis l'ouverture de l'écran : la ligne le dit.
          onError: ({ code }) => {
            if (code === "CASHIER_NOT_ALLOWED") {
              void invalider("/finance/cash-registers");
            }
          },
        })
      }
    >
      <ChampMontant
        nom="opening_balance_minor"
        libelle="Fonds de caisse compté"
        devise={caisse.currency}
        aide={
          caisse.last_closing_balance_minor === null
            ? undefined
            : `Dernière clôture : ${formatMontant(caisse.last_closing_balance_minor, caisse.currency)}.`
        }
        className="w-60"
      />
      <ActionsFormulaire libelle="Ouvrir la caisse" surAnnulation={surFin} />
    </Formulaire>
  );
}

function Cloture({
  session,
  surFin,
}: {
  session: SessionCaisse;
  surFin: () => void;
}) {
  const { currency: devise, expected_balance_minor: attendu } = session;
  const schema = z
    .object({
      closing_balance_minor: montantRequis(devise, {
        zero: true,
        message: messageCompte(devise),
      }),
      notes: z.string().trim().max(500, "500 caractères au maximum."),
    })
    .superRefine((saisie, contexte) => {
      if (saisie.closing_balance_minor !== attendu && saisie.notes.length < 5) {
        contexte.addIssue({
          code: "custom",
          path: ["notes"],
          message: "Expliquez l'écart en quelques mots (5 caractères au moins).",
        });
      }
    });
  const formulaire = useFormulaire({
    schema,
    valeurs: { closing_balance_minor: "", notes: "" },
  });
  const compteTexte = useWatch({
    control: formulaire.control,
    name: "closing_balance_minor",
  });
  const compte = enUniteMineure(compteTexte ?? "", devise);
  const ecart = compte === null ? null : compte - attendu;
  const cloturer = useEcriture<z.output<typeof schema>, SessionCaisse>({
    chemin: `/finance/cash-sessions/${session.id}/close`,
    corps: (saisie) => ({ ...saisie, notes: saisie.notes || null }),
    invalide: ["/finance"],
    succes: "Caisse clôturée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={cloturer.mutateAsync}>
      <ListeDefinitions
        elements={[
          {
            libelle: "Fonds à l'ouverture",
            valeur: formatMontant(session.opening_balance_minor, devise),
          },
          {
            libelle: "Espèces encaissées",
            valeur: formatMontant(session.cash_payments_minor, devise),
          },
          {
            libelle: "Remboursements",
            valeur: formatMontant(-session.cash_refunds_minor, devise),
          },
          {
            libelle: "Dépenses",
            valeur: formatMontant(-session.cash_expenses_minor, devise),
          },
          ...(session.cash_expense_returns_minor > 0
            ? [
                {
                  libelle: "Espèces rendues",
                  valeur: formatMontant(session.cash_expense_returns_minor, devise),
                },
              ]
            : []),
          {
            libelle: "Montant attendu",
            valeur: (
              <strong className="font-semibold">
                {formatMontant(attendu, devise)}
              </strong>
            ),
          },
        ]}
      />
      <ChampMontant
        nom="closing_balance_minor"
        libelle="Montant compté"
        devise={devise}
        className="w-60"
      />
      <p
        role="status"
        className={cn(
          "text-small",
          ecart ? "font-medium text-danger" : "text-texte-2",
        )}
      >
        {ecart === null
          ? "L'écart s'affiche dès que vous saisissez le montant compté."
          : ecart === 0
            ? "Aucun écart."
            : `Écart : ${formatMontant(ecart, devise)} (${ecart < 0 ? "il manque des espèces" : "il y a trop d'espèces"}).`}
      </p>
      <ChampZoneTexte
        nom="notes"
        libelle="Explication de l'écart"
        facultatif={!ecart}
        lignes={3}
        maxLength={500}
      />
      <ActionsFormulaire
        libelle="Clôturer la caisse"
        libelleEnCours="Clôture…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function Historique({ caisses }: { caisses: readonly Caisse[] }) {
  const liste = useListe<SessionCaisse>("/finance/cash-sessions", {
    filtres: ["cash_register_id"],
    parametres: { status: "closed" },
    parPage: 10,
  });
  return (
    <SectionPage titre="Clôtures précédentes">
      <TableauListe
        dense
        liste={liste}
        legende="Clôtures de caisse"
        entite={{ singulier: "clôture", pluriel: "clôtures" }}
        filtres={[
          {
            cle: "cash_register_id",
            libelle: "Caisse",
            options: caisses.map((c) => ({ valeur: c.id, libelle: c.name })),
          },
        ]}
        cle={(s) => s.id}
        colonnes={[
          {
            cle: "closed_at",
            titre: "Clôturée le",
            rendu: (s) => (s.closed_at ? formatDateHeure(s.closed_at) : "—"),
          },
          {
            cle: "register",
            titre: "Caisse",
            rendu: (s) => s.register.name,
          },
          {
            cle: "closed_by",
            titre: "Par",
            secondaire: true,
            mobile: "masquee",
            rendu: (s) => s.closed_by?.label ?? "—",
          },
          {
            cle: "notes",
            titre: "Explication",
            secondaire: true,
            mobile: "precision",
            rendu: (s) => s.notes ?? "—",
          },
          {
            cle: "expected",
            titre: "Attendu",
            alignement: "droite",
            mobile: "masquee",
            rendu: (s) => formatMontant(s.expected_balance_minor, s.currency),
          },
          {
            cle: "counted",
            titre: "Compté",
            alignement: "droite",
            mobile: "valeur",
            rendu: (s) => formatMontant(s.closing_balance_minor ?? 0, s.currency),
          },
          {
            cle: "difference",
            titre: "Écart",
            alignement: "droite",
            mobile: "precision",
            rendu: (s) =>
              s.difference_minor ? (
                <span className="font-medium text-danger">
                  {formatMontant(s.difference_minor, s.currency)}
                </span>
              ) : (
                "Aucun"
              ),
          },
        ]}
        vide={
          <p className="text-small text-texte-2">
            Aucune caisse n&apos;a encore été clôturée.
          </p>
        }
      />
    </SectionPage>
  );
}
