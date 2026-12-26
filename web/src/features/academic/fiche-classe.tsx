"use client";

/** Fiche d'une classe : contexte, cours, élèves et accès aux tâches du jour. */

import * as React from "react";
import Link from "next/link";
import {
  Archive,
  CalendarDays,
  ClipboardCheck,
  NotebookPen,
  Pencil,
  type LucideIcon,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Initiales } from "@/components/patterns/initiales";
import {
  MenuActions,
  type ActionMenu,
} from "@/components/patterns/menu-actions";
import {
  CorpsPage,
  EntetePage,
  SectionPage,
} from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { StatutClasse } from "@/features/academic/classes";
import { CoursClasse } from "@/features/academic/cours-classe";
import { FormulaireClasse } from "@/features/academic/formulaire-classe";
import { ReperesClasse } from "@/features/academic/reperes-classe";
import {
  compter,
  type Classe,
  type EleveDeClasse,
  type Liste,
} from "@/features/academic/types";
import { useRelecture } from "@/features/academic/version-perimee";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { pageExiste } from "@/lib/navigation/plan";
import { PARAMETRE_ANNEE, usePermissions } from "@/lib/session";

function ElevesClasse({ classe }: { classe: Classe }) {
  const { peut } = usePermissions();
  const lecture = useLecture<Liste<EleveDeClasse>>(
    `/academics/classes/${classe.id}/students`,
  );
  const eleves = lecture.data?.items ?? [];
  const filles = eleves.filter((eleve) => eleve.gender === "F").length;
  const garcons = eleves.filter((eleve) => eleve.gender === "M").length;
  const inscrire =
    peut("enrollment.create") && pageExiste("/eleves/inscriptions");
  return (
    <SectionPage
      titre="Élèves"
      aide={
        filles + garcons > 0
          ? `${compter(filles, "fille")} · ${compter(garcons, "garçon")}`
          : undefined
      }
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les élèves n'ont pas pu être chargés."
        estVide={(donnees) => donnees.items.length === 0}
        vide={
          <EmptyState
            title="Aucun élève n'est inscrit dans cette classe."
            action={
              inscrire && classe.status !== "archived" ? (
                <Button variant="secondary" asChild>
                  <Link href="/eleves/inscriptions">Inscrire des élèves</Link>
                </Button>
              ) : undefined
            }
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende={`Élèves de ${classe.display_name}`}
            lignes={items}
            cle={(ligne) => ligne.enrollment_id}
            href={
              pageExiste("/eleves/[id]")
                ? (ligne) => `/eleves/${ligne.student.id}`
                : undefined
            }
            colonnes={[
              {
                cle: "nom",
                titre: "Nom",
                rendu: (ligne) => (
                  <span className="flex items-center gap-3">
                    <Initiales nom={ligne.student.display_name} />
                    <span className="min-w-0">{ligne.student.display_name}</span>
                  </span>
                ),
              },
              {
                cle: "matricule",
                titre: "Matricule",
                rendu: (ligne) => (
                  <span className="font-mono text-caption">
                    {ligne.student.matricule}
                  </span>
                ),
              },
              {
                cle: "sexe",
                titre: "Sexe",
                mobile: "valeur",
                rendu: (ligne) =>
                  ligne.gender ?? <span className="text-texte-3">—</span>,
              },
              {
                cle: "naissance",
                titre: "Naissance",
                alignement: "droite",
                mobile: "masquee",
                rendu: (ligne) =>
                  ligne.birth_date ? (
                    formatDate(ligne.birth_date)
                  ) : (
                    <span className="text-texte-3">—</span>
                  ),
              },
              {
                cle: "inscription",
                titre: "Inscription",
                alignement: "droite",
                secondaire: true,
                mobile: "masquee",
                rendu: (ligne) => formatDate(ligne.enrollment_date),
              },
            ]}
          />
        )}
      </EtatLecture>
    </SectionPage>
  );
}

/** Écrans des autres domaines, ouverts sur la classe et son année. */
function liensClasse(
  classe: Classe,
  peut: (code: string) => boolean,
): ActionMenu[] {
  const liens: {
    libelle: string;
    icone: LucideIcon;
    permission: string;
    page: string;
    recherche: Record<string, string>;
  }[] = [
    // Rien à appeler ni à noter tant que la classe est vide.
    ...(classe.student_count > 0
      ? [
          {
            libelle: "Prendre l'appel",
            icone: ClipboardCheck,
            permission: "attendance.create",
            page: "/scolarite/presences",
            recherche: { class_id: classe.id },
          },
        ]
      : []),
    {
      libelle: "Emploi du temps",
      icone: CalendarDays,
      permission: "timetable.read",
      page: "/scolarite/emploi-du-temps",
      recherche: { vue: "classe", id: classe.id },
    },
    {
      libelle: "Évaluations et notes",
      icone: NotebookPen,
      permission: "grade.read",
      page: "/enseignement/evaluations",
      recherche: { class_id: classe.id },
    },
  ];
  return liens
    .filter(({ permission, page }) => peut(permission) && pageExiste(page))
    .map(({ libelle, icone, page, recherche }) => {
      const parametres = new URLSearchParams(recherche);
      if (classe.year.status !== "active") {
        parametres.set(PARAMETRE_ANNEE, classe.year.id);
      }
      return { libelle, icone, href: `${page}?${parametres}` };
    });
}

function Fiche({ classe }: { classe: Classe }) {
  const { peut } = usePermissions();
  const [edition, setEdition] = React.useState(false);
  const [archivage, setArchivage] = React.useState(false);
  const ouverte = ["planned", "active"].includes(classe.year.status);
  const gestion = peut("academic.class.manage") && ouverte;
  const archivee = classe.status === "archived";

  const archiver = useEcriture<void, Classe>({
    chemin: `/academics/classes/${classe.id}/archive`,
    corps: () => ({ version: classe.version }),
    invalide: ["/academics"],
    succes: `Classe ${classe.display_name} archivée.`,
    apresSucces: () => setArchivage(false),
  });
  const rouvrir = useEcriture<void, Classe>({
    methode: "PUT",
    chemin: `/academics/classes/${classe.id}`,
    corps: () => ({
      section_id: classe.section?.id ?? null,
      campus_id: classe.campus?.id ?? null,
      parallel_code: classe.parallel_code,
      display_name: classe.display_name,
      capacity: classe.capacity,
      status: "active",
      version: classe.version,
    }),
    invalide: ["/academics"],
    succes: `Classe ${classe.display_name} rouverte.`,
  });
  const relireSiPerimee = useRelecture();
  const [premier, ...autres] = archivee ? [] : liensClasse(classe, peut);
  const depasse =
    classe.capacity !== null && classe.student_count > classe.capacity;

  return (
    <CorpsPage>
      <EntetePage
        titre={classe.display_name}
        contexte={[
          classe.year.name,
          classe.section
            ? `${classe.grade.name}, ${classe.section.name}`
            : classe.grade.name,
          classe.several_campuses ? classe.campus?.name : null,
          classe.status === "active" ? null : (
            <StatutClasse key="statut" classe={classe} />
          ),
        ]}
        actions={
          <>
            {premier?.href ? (
              <Button asChild>
                <Link href={premier.href}>{premier.libelle}</Link>
              </Button>
            ) : null}
            {gestion && !archivee ? (
              <Button variant="secondary" onClick={() => setEdition(true)}>
                <Pencil
                  aria-hidden="true"
                  strokeWidth={1.75}
                  className="size-4"
                />
                Modifier
              </Button>
            ) : null}
            <MenuActions
              contour
              libelle={`Autres actions pour ${classe.display_name}`}
              actions={[
                ...autres,
                gestion &&
                  !archivee && {
                    libelle: "Archiver la classe",
                    icone: Archive,
                    destructive: true,
                    surChoix: () => {
                      archiver.reset();
                      setArchivage(true);
                    },
                  },
              ]}
            />
          </>
        }
      />
      {!ouverte ? (
        <Alerte titre={`L'année ${classe.year.name} est clôturée.`}>
          La classe se consulte, elle ne se modifie plus.
        </Alerte>
      ) : archivee ? (
        <Alerte
          titre="Cette classe est archivée."
          action={
            gestion ? (
              <Button
                variant="secondary"
                loading={rouvrir.isPending}
                loadingText="Réouverture…"
                onClick={() =>
                  rouvrir.mutate(undefined, { onError: relireSiPerimee })
                }
              >
                Rouvrir la classe
              </Button>
            ) : undefined
          }
        >
          {rouvrir.error?.message ??
            "Elle n'apparaît plus dans les listes ; son historique est conservé."}
        </Alerte>
      ) : depasse ? (
        <Alerte
          ton="attention"
          titre={`La capacité de ${classe.capacity} places est dépassée.`}
        />
      ) : null}

      <ReperesClasse classe={classe} />
      <CoursClasse
        classe={classe}
        modifiable={gestion && ["planned", "active"].includes(classe.status)}
      />
      {peut("student.read") ? <ElevesClasse classe={classe} /> : null}
      <DocumentsLies
        type="class"
        id={classe.id}
        libelle={classe.display_name}
        lectureSeule={!ouverte || archivee}
      />

      <Sheet open={edition} onOpenChange={setEdition}>
        <SheetContent
          titre="Modifier la classe"
          description={classe.year.name}
        >
          <FormulaireClasse
            key={classe.version}
            anneeId={classe.academic_year_id}
            classe={classe}
            surFin={() => setEdition(false)}
            surAnnulation={() => setEdition(false)}
          />
        </SheetContent>
      </Sheet>
      <ConfirmDialog
        open={archivage}
        onOpenChange={setArchivage}
        title={`Archiver ${classe.display_name} ?`}
        description={
          <p>
            La classe quitte les listes de l&apos;année {classe.year.name}. Ses
            cours, ses notes et ses présences restent consultables, et vous
            pourrez la rouvrir.
          </p>
        }
        confirmLabel="Archiver la classe"
        loadingLabel="Archivage…"
        variant="destructive"
        loading={archiver.isPending}
        error={archiver.error?.message}
        onConfirm={() =>
          archiver.mutate(undefined, { onError: relireSiPerimee })
        }
      />
    </CorpsPage>
  );
}

export function FicheClasse({ id }: { id: string }) {
  const lecture = useLecture<Classe>(`/academics/classes/${id}`);
  if (lecture.data) return <Fiche classe={lecture.data} />;
  return (
    <CorpsPage>
      <EntetePage titre="Classe" />
      <EtatLecture
        lecture={lecture}
        titreErreur={
          lecture.error?.statut === 404
            ? "Cette classe est introuvable."
            : "La classe n'a pas pu être chargée."
        }
      >
        {() => null}
      </EtatLecture>
    </CorpsPage>
  );
}
