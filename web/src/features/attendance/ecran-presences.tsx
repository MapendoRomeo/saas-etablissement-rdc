"use client";

import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { AppelsDuJour } from "@/features/attendance/appels-du-jour";
import { AssiduiteParClasse } from "@/features/attendance/assiduite";
import { Justificatifs } from "@/features/attendance/justificatifs";
import { usePermissions } from "@/lib/session";

/** Présences : l'appel du jour, l'assiduité et les justificatifs (E-10). */
export function EcranPresences() {
  const { peut } = usePermissions();
  const onglets = [
    { cle: "appels", libelle: "Appels", contenu: <AppelsDuJour /> },
    { cle: "assiduite", libelle: "Assiduité", contenu: <AssiduiteParClasse /> },
    ...(peut("attendance.justify")
      ? [
          {
            cle: "justificatifs",
            libelle: "Justificatifs",
            contenu: <Justificatifs />,
          },
        ]
      : []),
  ];
  return (
    <CorpsPage>
      <EntetePage titre="Présences" />
      <Onglets libelle="Présences" onglets={onglets} />
    </CorpsPage>
  );
}
