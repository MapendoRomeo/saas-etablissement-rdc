"use client";

/**
 * Bulletins d'une classe pour une période (US-12-02 à US-12-05, US-12-08) :
 * contrôles, génération, relecture, publication. L'écran propose l'étape
 * suivante ; les autres opérations sont dans le menu.
 */

import * as React from "react";
import Link from "next/link";
import {
  Check,
  CircleCheck,
  Clock,
  Download,
  FileClock,
  ListChecks,
  PenLine,
  Printer,
  RefreshCw,
} from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { Avancement } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { useTriLocal } from "@/components/patterns/tri-local";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { telecharger, type EchecApi } from "@/lib/api/client";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { useAnnee, usePermissions } from "@/lib/session";
import { useFiltresUrl } from "@/features/academic/filtres-url";
import { cn } from "@/lib/utils";
import { ListeControles } from "./controles";
import {
  LIBELLES_STATUT,
  bulletins as compterBulletins,
  incomplet,
  intitule,
  manques,
  place,
  pluriel,
  pourcentage,
} from "./format";
import { ActeDePublication } from "./publication";
import type {
  Bulletin,
  Controles,
  RefEleve,
  Reference,
  ResumeGeneration,
  StatutBulletin,
} from "./types";

/** Valeur d'URL du bulletin annuel, qui n'a pas de période. */
const ANNUEL = "annuel";

type Classe = { id: string; display_name: string };
type Periode = Reference & { parent_period_id: string | null; status: string };
type Synthese = {
  semesters: (Reference & { status: string; has_results: boolean })[];
  items: {
    enrollment_id: string;
    student: RefEleve;
    semesters: { period_id: string; percentage: string | null }[] | null;
    percentage: string | null;
    rank: number | null;
    decision: string | null;
  }[];
};

/** Une ligne par élève ; sans bulletin tant que l'année n'est pas générée. */
type Ligne = {
  cle: string;
  eleve: RefEleve;
  bulletin: Bulletin | null;
  pourcentage: string | null;
  rang: number | null;
  effectif: number;
  decision: string | null;
  semestres: Record<string, string | null>;
};

/** La classe entière est dans la page : elle se trie sans la redemander. */
const VALEURS_TRI: Readonly<
  Record<string, (ligne: Ligne) => string | number | null>
> = {
  eleve: (ligne) => ligne.eleve.display_name,
  percentage: (ligne) =>
    ligne.pourcentage === null ? null : Number(ligne.pourcentage),
  rank: (ligne) => ligne.rang,
  decision: (ligne) => ligne.decision,
  status: ({ bulletin }) => bulletin && LIBELLES_STATUT[bulletin.status],
};

const enPreparation = (bulletin: Bulletin) =>
  bulletin.status === "draft" || bulletin.status === "generated";

export function StatutBulletinTexte({
  statut,
  corrige = false,
}: {
  statut: StatutBulletin | null;
  /** Un avenant se prépare ; les familles lisent encore l'ancienne version. */
  corrige?: boolean;
}) {
  if (statut === null) return <Statut>À générer</Statut>;
  // Publié est l'état normal : seul ce qui reste à faire se remarque.
  if (statut === "published" || statut === "amended") {
    return <Statut>{LIBELLES_STATUT[statut]}</Statut>;
  }
  const suffixe = corrige ? " (avenant)" : "";
  return (
    <Statut
      ton={statut === "reviewed" ? "info" : "warning"}
      icone={statut === "reviewed" ? ListChecks : Clock}
    >
      {LIBELLES_STATUT[statut]}
      {suffixe}
    </Statut>
  );
}

function Filtre({
  libelle,
  valeur,
  options,
  surChoix,
}: {
  libelle: string;
  valeur: string;
  options: { valeur: string; libelle: string }[];
  surChoix: (valeur: string) => void;
}) {
  return (
    <Select value={valeur} onValueChange={surChoix}>
      <SelectTrigger
        aria-label={libelle}
        className="w-auto max-w-full gap-1.5 rounded-full border-transparent bg-survol pr-3.5 pl-4 text-small font-medium hover:border-transparent hover:bg-selection md:h-10"
      >
        <SelectValue placeholder={libelle} />
      </SelectTrigger>
      <SelectContent>
        {options.map((option) => (
          <SelectItem key={option.valeur} value={option.valeur}>
            {option.libelle}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

/** Semestres, leurs périodes, puis l'année. */
function optionsDePeriode(periodes: readonly Periode[]) {
  const options = periodes
    .filter((periode) => !periode.parent_period_id)
    .flatMap((semestre) => [
      { valeur: semestre.id, libelle: semestre.name },
      ...periodes
        .filter((periode) => periode.parent_period_id === semestre.id)
        .map((periode) => ({
          valeur: periode.id,
          libelle: `${semestre.name} · ${periode.name}`,
        })),
    ]);
  if (options.length > 0) {
    options.push({ valeur: ANNUEL, libelle: "Année (synthèse)" });
  }
  return options;
}

/** Le dernier semestre clôturé est celui dont on prépare les bulletins. */
function periodeParDefaut(periodes: readonly Periode[]): string {
  const semestres = periodes.filter((periode) => !periode.parent_period_id);
  const clos = semestres.filter((periode) =>
    ["closed", "locked"].includes(periode.status),
  );
  return (clos.at(-1) ?? semestres[0])?.id ?? "";
}

function DialoguePublication({
  bulletins,
  ouvert,
  surOuverture,
}: {
  bulletins: readonly Bulletin[];
  ouvert: boolean;
  surOuverture: (ouvert: boolean) => void;
}) {
  const [avecIncomplets, setAvecIncomplets] = React.useState(false);
  const [vide, setVide] = React.useState(false);
  const incomplets = bulletins.filter(incomplet);
  const retenus = avecIncomplets
    ? bulletins
    : bulletins.filter((bulletin) => !incomplet(bulletin));
  const publier = useEcriture<
    { ids: string[]; accept_incomplete: boolean },
    { published: number; notified_accounts: number }
  >({
    chemin: "/report-cards/publish",
    invalide: ["/report-cards"],
    succes: ({ published }) =>
      `${compterBulletins(published)} ${published > 1 ? "publiés" : "publié"}. Les familles sont prévenues.`,
    apresSucces: () => surOuverture(false),
  });
  const id = React.useId();
  const nombre = retenus.length;
  return (
    <ConfirmDialog
      open={ouvert}
      onOpenChange={surOuverture}
      title={
        nombre === 1 ? "Publier ce bulletin ?" : `Publier ${nombre} bulletins ?`
      }
      description={
        <ActeDePublication
          nombre={nombre}
          objet={
            nombre === 1
              ? retenus[0]!.student.display_name
              : (bulletins[0]?.class.display_name ?? "")
          }
          detail={bulletins[0] ? intitule(bulletins[0]) : ""}
        >
          {incomplets.length > 0 ? (
            <div className="flex items-start gap-3 rounded-lg bg-alerte-fond p-4">
              <Checkbox
                id={id}
                checked={avecIncomplets}
                onCheckedChange={(coche) => {
                  setAvecIncomplets(coche === true);
                  setVide(false);
                }}
              />
              <label htmlFor={id} className="text-texte-1">
                Publier aussi{" "}
                {incomplets.length > 1
                  ? `les ${incomplets.length} bulletins incomplets`
                  : `le bulletin incomplet de ${incomplets[0]!.student.display_name}`}
                . Les notes manquantes y sont affichées « — » et ne comptent
                pas.
              </label>
            </div>
          ) : null}
        </ActeDePublication>
      }
      confirmLabel={nombre > 0 ? `Publier (${nombre})` : "Publier"}
      loading={publier.isPending}
      loadingLabel="Publication…"
      error={
        vide
          ? "Tous ces bulletins sont incomplets : cochez la case pour les publier en l'état."
          : publier.error?.message
      }
      onConfirm={() => {
        if (nombre === 0) {
          setVide(true);
          return;
        }
        publier.mutate({
          ids: retenus.map((bulletin) => bulletin.id),
          accept_incomplete: avecIncomplets,
        });
      }}
    />
  );
}

/**
 * Le chemin d'un bulletin, en trois temps : généré, relu, publié. Chaque temps
 * dit combien d'élèves l'ont passé ; ce qui reste est hachuré.
 */
function Etapes({
  total,
  generes,
  relus,
  publies,
}: {
  total: number;
  generes: number;
  relus: number;
  publies: number;
}) {
  const etapes = [
    { nom: "Générés", fait: generes },
    { nom: "Relus", fait: relus },
    { nom: "Publiés", fait: publies },
  ];
  // La première étape inachevée est celle où en est la classe.
  const courante = etapes.findIndex(({ fait }) => fait < total);
  return (
    <ol className="grid gap-x-8 gap-y-5 rounded-xl bg-lilas p-5 text-encre-lilas md:grid-cols-3 md:p-6">
      {etapes.map(({ nom, fait }, rang) => (
        <li
          key={nom}
          aria-current={rang === courante ? "step" : undefined}
          className="flex flex-col gap-2"
        >
          <div className="flex items-baseline justify-between gap-3 md:flex-col md:gap-0">
            <span
              className={cn(
                "flex items-center gap-2 text-small font-semibold",
                courante >= 0 && rang > courante && "opacity-80",
              )}
            >
              <span
                aria-hidden="true"
                className={cn(
                  "inline-flex size-6 items-center justify-center rounded-full text-micro",
                  fait >= total
                    ? "bg-encre-lilas text-lilas"
                    : "bg-fond text-texte-1",
                )}
              >
                {fait >= total ? (
                  <Check strokeWidth={2.5} className="size-3.5" />
                ) : (
                  rang + 1
                )}
              </span>
              {nom}
            </span>
            <GrandChiffre>{`${fait} sur ${total}`}</GrandChiffre>
          </div>
          <Avancement
            fait={fait}
            total={total}
            libelle={`${nom} : ${fait} bulletins sur ${total}`}
          />
        </li>
      ))}
    </ol>
  );
}

function resumeGeneration(resume: ResumeGeneration): string {
  const parties = [
    resume.created > 0 && `${resume.created} créés`,
    resume.updated > 0 && `${resume.updated} mis à jour`,
    resume.unchanged > 0 && `${resume.unchanged} inchangés`,
    resume.already_published > 0 &&
      `${resume.already_published} déjà publiés, non modifiés`,
  ].filter(Boolean);
  return parties.length > 0
    ? `Bulletins : ${parties.join(", ")}.`
    : "Aucun bulletin à générer.";
}

function Atelier({
  classe,
  periode,
  lectureSeule,
}: {
  classe: Classe;
  periode: string;
  lectureSeule: boolean;
}) {
  const { peut } = usePermissions();
  const prepare = peut("reportcard.generate");
  const publie = peut("reportcard.publish");
  const annuel = periode === ANNUEL;
  const hrefConduite = `/enseignement/bulletins/conduite?class_id=${classe.id}&period_id=${periode}`;
  const cible = {
    class_id: classe.id,
    period_id: annuel ? undefined : periode,
  };
  const liste = useLecture<{ items: Bulletin[]; can_appraise?: boolean }>(
    "/report-cards",
    { parametres: { ...cible, type: annuel ? "annual" : undefined } },
  );
  const controles = useLecture<Controles>(
    prepare ? "/report-cards/checks" : null,
    { parametres: cible },
  );
  const synthese = useLecture<Synthese>(
    prepare && annuel ? "/report-cards/annual" : null,
    { parametres: { class_id: classe.id } },
  );

  const [provisoire, setProvisoire] = React.useState(false);
  // La sélection survit à la fermeture : le dialogue garde son texte pendant
  // qu'il disparaît. `essai` donne un dialogue neuf à chaque ouverture.
  const [publication, setPublication] = React.useState<{
    ids: string[];
    ouverte: boolean;
    essai: number;
  }>({ ids: [], ouverte: false, essai: 0 });
  const demanderPublication = (ids: string[]) =>
    setPublication(({ essai }) => ({ ids, ouverte: true, essai: essai + 1 }));
  const [echecPdf, setEchecPdf] = React.useState<EchecApi | null>(null);
  const generer = useEcriture<{ allow_open_period: boolean }, ResumeGeneration>({
    chemin: "/report-cards/generate",
    corps: (options) => ({
      class_id: classe.id,
      period_id: annuel ? null : periode,
      ...options,
    }),
    invalide: ["/report-cards"],
    succes: resumeGeneration,
    apresSucces: () => setProvisoire(false),
  });
  const relire = useEcriture<{ ids: string[] }, { reviewed: number }>({
    chemin: "/report-cards/review",
    invalide: ["/report-cards"],
    succes: ({ reviewed }) =>
      reviewed > 1 ? `${reviewed} bulletins relus.` : "Bulletin relu.",
  });

  const bulletins = liste.data?.items ?? [];
  const aRelire = bulletins.filter(enPreparation);
  const aPublier = bulletins.filter((b) => b.status === "reviewed");
  const bilan = controles.data;
  const demanderGeneration = () => {
    if (bilan?.period_open) setProvisoire(true);
    else generer.mutate({ allow_open_period: false });
  };
  const ouvrirPdf = async (chemin: string, nom: string) => {
    setEchecPdf(null);
    const resultat = await telecharger(chemin, nom);
    if (!resultat.ok) setEchecPdf(resultat);
  };
  const pdfDeClasse = () => {
    const recherche = new URLSearchParams({ class_id: classe.id });
    if (!annuel) recherche.set("period_id", periode);
    void ouvrirPdf(`/report-cards/pdf?${recherche}`, "bulletins.pdf");
  };

  const boutonGenerer = (variante: "primary" | "secondary") => (
    <Button
      variant={variante}
      loading={generer.isPending}
      loadingText="Génération…"
      disabled={!bilan?.can_generate}
      onClick={demanderGeneration}
    >
      <RefreshCw aria-hidden="true" className="size-4.5" />
      Générer les bulletins
    </Button>
  );

  // Une seule action pleine : l'étape suivante de la classe.
  let etape: React.ReactNode = null;
  if (!lectureSeule && liste.data) {
    if (aPublier.length > 0 && aRelire.length === 0 && publie) {
      etape = (
        <Button onClick={() => demanderPublication(aPublier.map((b) => b.id))}>
          {aPublier.length > 1
            ? `Publier ${aPublier.length} bulletins`
            : "Publier le bulletin"}
        </Button>
      );
    } else if (aRelire.length > 0 && prepare) {
      etape = (
        <Button asChild>
          <Link href={`/enseignement/bulletins/${aRelire[0]!.id}`}>
            Relire ({aRelire.length})
          </Link>
        </Button>
      );
    } else if (bulletins.length === 0 && prepare) {
      etape = boutonGenerer("primary");
    } else if (liste.data.can_appraise && !prepare) {
      // Le titulaire, ou son remplaçant du jour, sans préparer les bulletins.
      etape = (
        <Button asChild variant="secondary">
          <Link href={hrefConduite}>Conduite et application</Link>
        </Button>
      );
    }
  }

  const lignes: Ligne[] =
    annuel && synthese.data
      ? synthese.data.items.map((item) => {
          const bulletin =
            bulletins.find((b) => b.enrollment_id === item.enrollment_id) ??
            null;
          return {
            cle: item.enrollment_id,
            eleve: item.student,
            bulletin,
            pourcentage: item.percentage,
            rang: item.rank,
            effectif: synthese.data.items.length,
            decision: item.decision,
            semestres: Object.fromEntries(
              (item.semesters ?? []).map((s) => [s.period_id, s.percentage]),
            ),
          };
        })
      : bulletins.map((bulletin) => ({
          cle: bulletin.id,
          eleve: bulletin.student,
          bulletin,
          pourcentage: bulletin.percentage,
          rang: bulletin.rank,
          effectif: bulletin.class_size,
          decision: bulletin.decision,
          semestres: {},
        }));
  const triees = useTriLocal(lignes, VALEURS_TRI);

  const colonnes: Colonne<Ligne>[] = [
    {
      cle: "eleve",
      titre: "Élève",
      triable: true,
      rendu: ({ eleve, bulletin }) => (
        <span className="flex items-center gap-3">
          <Initiales nom={eleve.display_name} />
          <span className="flex min-w-0 flex-col">
            {bulletin ? (
              <Link
                href={`/enseignement/bulletins/${bulletin.id}`}
                className="font-semibold break-words hover:text-action"
              >
                {eleve.display_name}
              </Link>
            ) : (
              <span className="font-medium break-words">
                {eleve.display_name}
              </span>
            )}
            {bulletin && incomplet(bulletin) ? (
              <span className="text-caption font-medium text-alerte">
                {manques(bulletin)}
              </span>
            ) : null}
          </span>
        </span>
      ),
    },
    ...(annuel ? (synthese.data?.semesters ?? []) : []).map(
      (semestre): Colonne<Ligne> => ({
        cle: semestre.id,
        titre: semestre.name,
        alignement: "droite",
        secondaire: true,
        mobile: "precision",
        rendu: (ligne) => pourcentage(ligne.semestres[semestre.id]),
      }),
    ),
    {
      cle: "percentage",
      titre: annuel ? "Année" : "Résultat",
      triable: true,
      alignement: "droite",
      mobile: "valeur",
      rendu: (ligne) => (
        <span className="text-body font-semibold">
          {pourcentage(ligne.pourcentage)}
        </span>
      ),
    },
    {
      cle: "rank",
      titre: "Place",
      triable: true,
      alignement: "droite",
      rendu: (ligne) => place(ligne.rang, ligne.effectif),
    },
    {
      cle: "decision",
      titre: "Décision",
      triable: true,
      rendu: (ligne) => ligne.decision ?? "—",
    },
    {
      cle: "conduct",
      titre: "Conduite",
      secondaire: true,
      mobile: "masquee",
      rendu: ({ bulletin }) => bulletin?.conduct ?? "—",
    },
    {
      cle: "status",
      titre: "Statut",
      triable: true,
      rendu: ({ bulletin }) => (
        <StatutBulletinTexte
          statut={bulletin?.status ?? null}
          corrige={(bulletin?.revision ?? 1) > 1}
        />
      ),
    },
  ];

  const erreur = generer.error ?? relire.error;
  const effectif = bilan?.summary.student_count ?? 0;
  return (
    <>
      {prepare && bilan && effectif > 0 ? (
        <Etapes
          total={effectif}
          generes={bulletins.length}
          relus={bulletins.length - aRelire.length}
          publies={bilan.summary.published}
        />
      ) : null}
      {prepare ? (
        <SectionPage
          titre="Contrôles"
          aide={
            bilan
              ? `${bilan.summary.with_result} élèves notés sur ${bilan.summary.student_count} · ${bilan.summary.subject_count} cours`
              : undefined
          }
        >
          <EtatLecture
            lecture={controles}
            titreErreur="Les contrôles n'ont pas pu être faits."
            chargement={
              <p role="status" className="differe text-small text-texte-2">
                Vérification de la classe…
              </p>
            }
          >
            {(donnees) => <ListeControles controles={donnees} />}
          </EtatLecture>
        </SectionPage>
      ) : null}

      <SectionPage
        titre="Bulletins"
        aide={
          bilan && bulletins.length > 0
            ? `${aRelire.length} à relire · ${pluriel(aPublier.length, "relu", "relus")} · ${pluriel(bilan.summary.published, "publié", "publiés")}`
            : undefined
        }
        actions={
          <>
            {etape}
            <MenuActions
              contour
              libelle="Autres opérations sur la classe"
              actions={[
                prepare &&
                  !lectureSeule && {
                    libelle: "Conduite et application",
                    icone: PenLine,
                    href: hrefConduite,
                  },
                prepare &&
                  !lectureSeule &&
                  bulletins.length > 0 && {
                    libelle: "Régénérer la classe",
                    icone: RefreshCw,
                    desactivee: !bilan?.can_generate || generer.isPending,
                    surChoix: demanderGeneration,
                  },
                prepare &&
                  !lectureSeule &&
                  aRelire.length > 0 && {
                    libelle: `Marquer comme relus (${aRelire.length})`,
                    icone: ListChecks,
                    desactivee: relire.isPending,
                    surChoix: () =>
                      relire.mutate({ ids: aRelire.map((b) => b.id) }),
                  },
                bulletins.length > 0 && {
                  libelle: "Télécharger toute la classe (PDF)",
                  icone: Printer,
                  surChoix: pdfDeClasse,
                },
              ]}
            />
          </>
        }
      >
        {erreur && !provisoire ? (
          <AlerteErreur titre={erreur.message} requestId={erreur.requestId} />
        ) : null}
        {echecPdf ? (
          <AlerteErreur
            titre={echecPdf.message}
            requestId={echecPdf.requestId}
          />
        ) : null}
        <EtatLecture
          lecture={annuel && prepare ? (synthese.data ? liste : synthese) : liste}
          titreErreur="Les bulletins n'ont pas pu être chargés."
        >
          {() =>
            lignes.length === 0 ? (
              <EmptyState
                icon={FileClock}
                title={
                  prepare
                    ? "Aucun bulletin généré pour cette période."
                    : "Aucun bulletin publié pour cette période."
                }
                description={
                  prepare
                    ? bilan && !bilan.can_generate
                      ? "Corrigez d'abord les points bloquants ci-dessus."
                      : "La génération calcule les totaux, les rangs et les décisions de toute la classe. Rien n'est visible des familles avant la publication."
                    : undefined
                }
              />
            ) : (
              <Tableau
                legende={`Bulletins de ${classe.display_name}`}
                lignes={triees.lignes}
                tri={triees.tri}
                surTri={triees.surTri}
                cle={(ligne) => ligne.cle}
                colonnes={colonnes}
                actions={({ bulletin, eleve }) =>
                  bulletin ? (
                    <MenuActions
                      libelle={`Actions pour ${eleve.display_name}`}
                      actions={[
                        prepare &&
                          !lectureSeule &&
                          enPreparation(bulletin) && {
                            libelle: "Marquer comme relu",
                            icone: ListChecks,
                            surChoix: () => relire.mutate({ ids: [bulletin.id] }),
                          },
                        publie &&
                          !lectureSeule &&
                          bulletin.status === "reviewed" && {
                            libelle: "Publier",
                            icone: CircleCheck,
                            surChoix: () => demanderPublication([bulletin.id]),
                          },
                        {
                          libelle: "Télécharger le PDF",
                          icone: Download,
                          surChoix: () =>
                            void ouvrirPdf(
                              `/report-cards/${bulletin.id}/pdf`,
                              `bulletin-${bulletin.number}.pdf`,
                            ),
                        },
                      ]}
                    />
                  ) : null
                }
              />
            )
          }
        </EtatLecture>
      </SectionPage>

      <ConfirmDialog
        open={provisoire}
        onOpenChange={(ouvert) => {
          setProvisoire(ouvert);
          if (!ouvert) generer.reset();
        }}
        title="Générer des bulletins provisoires ?"
        description={
          <p>
            La période n&apos;est pas clôturée : des notes peuvent encore
            changer. Vous pourrez relire ces bulletins, mais pas les publier
            avant la clôture.
          </p>
        }
        confirmLabel="Générer"
        loading={generer.isPending}
        loadingLabel="Génération…"
        error={generer.error?.message}
        onConfirm={() => generer.mutate({ allow_open_period: true })}
      />
      <DialoguePublication
        key={publication.essai}
        bulletins={bulletins.filter((b) => publication.ids.includes(b.id))}
        ouvert={publication.ouverte}
        surOuverture={(ouverte) =>
          setPublication((avant) => ({ ...avant, ouverte }))
        }
      />
    </>
  );
}

export function EcranBulletins() {
  const { annee, lectureSeule } = useAnnee();
  const { lire, modifier } = useFiltresUrl();
  const classes = useLecture<{ items: Classe[] }>(
    annee ? "/academics/classes" : null,
    { parametres: { year_id: annee?.id } },
  );
  const calendrier = useLecture<{ periods: Periode[] }>(
    annee ? `/academics/years/${annee.id}` : null,
  );
  const periodes = calendrier.data?.periods ?? [];
  const listeClasses = classes.data?.items ?? [];
  const classe =
    listeClasses.find((c) => c.id === lire("class_id")) ?? listeClasses[0];
  const options = optionsDePeriode(periodes);
  const demandee = lire("period_id");
  const periode = options.some((option) => option.valeur === demandee)
    ? demandee
    : periodeParDefaut(periodes);

  return (
    <CorpsPage>
      <EntetePage
        titre="Bulletins"
        precision={classe?.display_name}
        contexte={[annee?.name, lectureSeule ? "Année clôturée" : null]}
      />
      {!annee ? (
        <EmptyState
          title="Aucune année scolaire n'est active."
          description="Les bulletins se préparent pour l'année en cours."
          action={
            <Button asChild variant="secondary">
              <Link href="/configuration/annees">Voir les années</Link>
            </Button>
          }
        />
      ) : (
        <EtatLecture
          lecture={classes.data ? calendrier : classes}
          titreErreur="Les classes n'ont pas pu être chargées."
        >
          {() =>
            !classe || !periode ? (
              <EmptyState
                title={
                  classe
                    ? "Cette année n'a pas encore de période."
                    : "Aucune classe pour cette année."
                }
                action={
                  <Button asChild variant="secondary">
                    <Link
                      href={classe ? "/configuration/annees" : "/scolarite/classes"}
                    >
                      {classe ? "Définir les périodes" : "Voir les classes"}
                    </Link>
                  </Button>
                }
              />
            ) : (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  <Filtre
                    libelle="Classe"
                    valeur={classe.id}
                    options={listeClasses.map((c) => ({
                      valeur: c.id,
                      libelle: c.display_name,
                    }))}
                    surChoix={(valeur) => modifier({ class_id: valeur })}
                  />
                  <Filtre
                    libelle="Période"
                    valeur={periode}
                    options={options}
                    surChoix={(valeur) => modifier({ period_id: valeur })}
                  />
                </div>
                {/* Changer de classe ou de période repart d'un état neuf. */}
                <Atelier
                  key={`${classe.id}-${periode}`}
                  classe={classe}
                  periode={periode}
                  lectureSeule={lectureSeule}
                />
              </>
            )
          }
        </EtatLecture>
      )}
    </CorpsPage>
  );
}
