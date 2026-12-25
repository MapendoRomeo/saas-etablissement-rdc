import type { Metadata } from "next";
import { CorpsPage } from "@/components/patterns/page";
import { RolesPersonnalises } from "@/features/roles/roles-personnalises";

/* Rôles personnalisés de l'établissement (US-03-02, FR-IAM-005,
 * UX-IAM-04) : l'administrateur consulte les rôles qu'il a composés à
 * partir des permissions de tenant, leur portée (« Établissement »), leur
 * état et leur utilisation. */

export const metadata: Metadata = {
  title: "Rôles personnalisés",
  description:
    "Composez des rôles personnalisés à partir des permissions de votre établissement pour adapter les accès aux besoins de l'école.",
};

export default function RolesPersonnalisesPage() {
  return (
    <CorpsPage>
      <RolesPersonnalises />
    </CorpsPage>
  );
}
