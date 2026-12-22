// Vercel function: POST /api/wake { wakeToken } -> { delivered }
import { serve } from "../lib/http.js";

export default function handler(req, res) {
  return serve(req, res, "wake");
}
