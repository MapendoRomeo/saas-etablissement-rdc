import { relayerVerification } from "@/features/reportcard/relais-verification";

/** Vérification d'un bulletin imprimé, par le code de son code QR, sans session. */
export async function GET(
  request: Request,
  { params }: { params: Promise<{ code: string }> },
): Promise<Response> {
  return relayerVerification(request, (await params).code);
}
