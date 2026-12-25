import { TriangleAlert } from "lucide-react";
import { APLATS, aplatMatiere } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { formatDecimal } from "@/lib/format";
import { cn } from "@/lib/utils";
import { ecartHeures } from "./semaine";
import type { VolumeCours } from "./types";

/** « 4 h », ou un tiret si le volume n'est pas défini. */
export function heures(valeur: string | null): string {
  return valeur === null ? "—" : `${formatDecimal(valeur)} h`;
}

export function EcartVolume({ cours }: { cours: VolumeCours }) {
  const ecart = ecartHeures(cours.planned_hours, cours.weekly_hours);
  if (ecart === null) return <Statut>Non défini</Statut>;
  if (ecart === 0) return <Statut>Complet</Statut>;
  const valeur = heures(String(Math.abs(ecart)));
  return ecart < 0 ? (
    <Statut>{`${valeur} à placer`}</Statut>
  ) : (
    <Statut ton="warning" icone={TriangleAlert}>
      {`${valeur} en trop`}
    </Statut>
  );
}

/** Heures planifiées de chaque cours, face au volume prévu au programme. */
export function Volumes({ cours }: { cours: readonly VolumeCours[] }) {
  return (
    <SectionPage
      titre="Heures par cours"
      aide="Une séance compte pour une heure de cours, une séance double pour deux."
      className="sans-impression"
    >
      <Tableau
        legende="Heures planifiées et prévues par cours"
        lignes={cours}
        cle={(c) => c.class_subject_id}
        colonnes={[
          {
            cle: "cours",
            titre: "Cours",
            rendu: (c) => (
              <span
                className={cn(
                  "inline-block rounded-full px-3 py-1 text-small font-semibold",
                  APLATS[aplatMatiere(c.subject.name)],
                )}
              >
                {c.subject.name}
              </span>
            ),
          },
          {
            cle: "enseignant",
            titre: "Enseignant",
            rendu: (c) =>
              c.teacher?.display_name ?? (
                <Statut ton="warning" icone={TriangleAlert}>
                  À affecter
                </Statut>
              ),
          },
          {
            cle: "planifie",
            titre: "Heures placées",
            mobile: "valeur",
            rendu: (c) => (
              <span className="flex items-center gap-3">
                {c.weekly_hours !== null && Number(c.weekly_hours) > 0 ? (
                  <Avancement
                    fait={Number(c.planned_hours)}
                    total={Number(c.weekly_hours)}
                    libelle="Part des heures placées"
                    className="hidden h-2 w-20 text-encre-menthe md:flex xl:w-28"
                  />
                ) : null}
                <span className="whitespace-nowrap tabular">
                  {heures(c.planned_hours)}
                  {c.weekly_hours !== null ? (
                    <span className="text-texte-3">
                      {" "}
                      sur {heures(c.weekly_hours)}
                    </span>
                  ) : null}
                </span>
              </span>
            ),
          },
          {
            cle: "ecart",
            titre: "Reste",
            rendu: (c) => <EcartVolume cours={c} />,
          },
        ]}
      />
    </SectionPage>
  );
}
