// Vercel function: POST /api/register { deviceToken, environment } -> { wakeToken }
import { serve } from "../lib/http.js";

export default function handler(req, res) {
  return serve(req, res, "register");
}
