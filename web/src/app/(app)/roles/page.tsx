import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
import { RolesSysteme } from "@/features/roles/roles-systeme";

/* Rôles système et permissions (US-03-01, FR-IAM-004, FR-IAM-012, PRD § 9) :
 * l'administrateur consulte les rôles système de l'établissement, fournis
 * prêts à l'emploi avec leurs permissions non modifiables. */

export const metadata: Metadata = {
  title: "Rôles système",
  description:
    "Consultez les rôles système fournis à votre établissement et les permissions associées.",
};

export default function RolesPage() {
  return (
    <CorpsPage>
      <RolesSysteme />
    </CorpsPage>
  );
}
