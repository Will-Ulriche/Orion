import { serve } from "https://deno.land/std@0.168.0/http/server.ts";
import {
  corsHeaders,
  jsonResponse,
  requireSuperAdmin,
} from "../_shared/adminAuth.ts";

serve(async (req) => {
  if (req.method === "OPTIONS") {
    return new Response("ok", { headers: corsHeaders });
  }

  try {
    const auth = await requireSuperAdmin(req);
    if (!auth.ok) {
      return jsonResponse({ error: auth.error }, auth.status);
    }

    let page = 1;
    let perPage = 100;
    let staffSchoolId = "";
    try {
      const body = await req.json();
      if (body?.staffSchoolId || body?.staff_school_id) {
        staffSchoolId = String(body.staffSchoolId ?? body.staff_school_id).trim();
      }
      if (body?.page) page = parseInt(String(body.page), 10) || 1;
      if (body?.perPage || body?.per_page) {
        perPage = parseInt(String(body.perPage ?? body.per_page), 10) || 100;
      }
    } catch {
      const url = new URL(req.url);
      staffSchoolId = (url.searchParams.get("staffSchoolId") || "").trim();
      page = parseInt(url.searchParams.get("page") || "1", 10) || 1;
      perPage = parseInt(url.searchParams.get("per_page") || "100", 10) || 100;
    }

    // Lecture ciblée du personnel actif d'un établissement pour le Super-Admin
    // (évite d'ouvrir la RLS de `public.staff` ou d'affaiblir le cloisonnement local).
    if (staffSchoolId) {
      const { data: staffRows, error: staffErr } = await auth.adminClient
        .from("staff")
        .select(
          "id, school_id, nom, prenoms, matricule, type_personnel, fonction, email, telephone_principal, est_actif",
        )
        .eq("school_id", staffSchoolId)
        .eq("est_actif", true)
        .order("nom", { ascending: true })
        .order("prenoms", { ascending: true });

      if (staffErr) {
        return jsonResponse({ error: staffErr.message }, 400);
      }

      return jsonResponse({ staff: staffRows ?? [] });
    }

    perPage = Math.min(Math.max(perPage, 1), 1000);

    const { data, error } = await auth.adminClient.auth.admin.listUsers({
      page,
      perPage,
    });

    if (error) {
      return jsonResponse({ error: error.message }, 400);
    }

    return jsonResponse(data);
  } catch (error) {
    return jsonResponse({ error: (error as Error).message }, 500);
  }
});
