import { relayerSuivi } from "@/features/demandes/relais";

/** Suivi d'une demande par le jeton reçu par e-mail, sans session (UX-PLT-02). */
export async function GET(
  request: Request,
  { params }: { params: Promise<{ token: string }> },
): Promise<Response> {
  return relayerSuivi(request, (await params).token);
}
