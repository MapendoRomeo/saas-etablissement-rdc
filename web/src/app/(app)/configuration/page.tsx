import type { Metadata } from "next";
import { EcranMiseEnService } from "@/features/tenant/mise-en-service";

export const metadata: Metadata = {
  title: "Mise en service",
  description: "Les étapes de configuration de votre établissement.",
};

export default function MiseEnServicePage() {
  return <EcranMiseEnService />;
}
