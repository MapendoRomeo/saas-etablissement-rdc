import type { Metadata } from "next";
import { EcranOffres } from "@/features/abonnements/offres";

export const metadata: Metadata = {
  title: "Offres",
  description: "Prix, modules et délais des offres de la plateforme.",
};

export default function Page() {
  return <EcranOffres />;
}
