/**
 * Hermes token-saving flow for OpenCode.
 *
 * The Hermes MCP server already exposes search/fetch/context. What was missing
 * was a *flow*: an agent that has both `read` and `hermes_context` will still
 * read whole files unless told not to, and nobody measures the result.
 *
 * This plugin contributes three things:
 *
 *   1. the retrieval protocol, injected into the system prompt once per turn
 *   2. a `hermes_context` tool that does not depend on the MCP server being up
 *      (it shells out to the `hermes` binary; MCP remains the primary path)
 *   3. a file-to-buffer ledger: every `read`/`grep`/`bash` output is recorded
 *      so the savings claim can be audited against real sessions, not just a
 *      benchmark
 *
 * Optional: set HERMES_READ_GUARD=1 to make `read` on files over
 * HERMES_READ_GUARD_BYTES return a window instead of the whole file.
 *
 * Measured flow, per coding question:
 *   hermes_context(query)            ~0.5-2k tokens
 *   -> if answer missing: hermes_fetch(node) or read offset/limit
 *   -> never: read a 400+ line file to answer a question
 */

import { type Plugin, tool } from "@opencode-ai/plugin"
import { execFile } from "node:child_process"
import { appendFile, mkdir, stat } from "node:fs/promises"
import { homedir } from "node:os"
import { dirname, isAbsolute, join } from "node:path"
import { promisify } from "node:util"

const exec = promisify(execFile)

const HERMES_BIN = process.env.HERMES_BIN || "hermes"
const CONTEXT_BUDGET = Number(process.env.HERMES_CONTEXT_BUDGET || 1500)
const PROTOCOL_ENABLED = process.env.HERMES_FLOW_PROTOCOL !== "0"
const READ_GUARD = process.env.HERMES_READ_GUARD === "1"
const READ_GUARD_BYTES = Number(process.env.HERMES_READ_GUARD_BYTES || 12_000)
const READ_GUARD_LINES = Number(process.env.HERMES_READ_GUARD_LINES || 160)
const LEDGER = process.env.HERMES_F2B_LEDGER || join(homedir(), ".cache", "hermes", "f2b.jsonl")
const AUTO_INDEX = process.env.HERMES_AUTO_INDEX !== "0"

const PROTOCOL = `
## Hermes retrieval protocol (enforced, token-saving)

Before answering any question about this repository:

1. Call \`hermes_context\` (or \`hermes_pack\` when MCP is not configured)
   with the question itself as the query and
   budget_tokens=${CONTEXT_BUDGET}. It returns the best code chunks plus the
   measured \`used_tokens\` / \`baseline_tokens\` and a savings percentage.
2. If the pack answers the question, stop reading. Do not "just check" the
   whole file.
3. If it does not, call \`hermes_fetch\` on a specific node, or \`read\` with
   explicit offset/limit. Never read a whole file over ~400 lines to answer a
   question, and never re-read a file already in context.
4. Prefer \`hermes_context\` / \`hermes_pack\` over \`grep\`: grep costs a round trip and then
   forces a full file read anyway.
5. Report the pack's \`savings_pct\` when you answer, so the saving is auditable.

### Refactors (rename, signature change, split a class)

1. \`hermes_callsites\` with the symbol: every use, attributed to its enclosing
   node, with a snippet. It also returns the \`bodies\` (struct/impl) and
   \`parent\` nodes worth fetching.
2. \`hermes_fetch\` those bodies — that is the code you are changing.
3. For each call site you edit, \`hermes_window <node_id> --line <n> --radius 12\`
   instead of reading the caller file. Comments, imports and schema strings
   need only the snippet.
4. Do not read every caller file up front; the compiler will point at the ones
   that still need attention.

Worked example — "how does fetch decide a node is stale?":
  hermes_context("how does fetch decide a node is stale?")  -> ~1.5k tokens
  (baseline: grep + read 4 files = ~17k tokens, 91% saved)
`.trim()

const tokensOf = (s: string) => Math.ceil(Buffer.byteLength(s, "utf8") / 4)

async function record(entry: Record<string, unknown>) {
  try {
    await mkdir(dirname(LEDGER), { recursive: true })
    await appendFile(LEDGER, JSON.stringify({ at: new Date().toISOString(), ...entry }) + "\n")
  } catch {
    // Observability must never break a session.
  }
}

const hermesFlow: Plugin = async ({ directory }) => {
  // Every Hermes call is project-scoped: the CLI resolves the git root from
  // its cwd. Without this the plugin would index/answer for whatever directory
  // OpenCode happened to be started from, not the repo being worked on.
  const projectDir = directory || process.cwd()

  const call = (args: string[], timeout = 30_000) =>
    exec(HERMES_BIN, args, { cwd: projectDir, maxBuffer: 8 * 1024 * 1024, timeout })

  // Keep the index warm without blocking startup. Indexing is incremental, so
  // a no-op run costs milliseconds; a fresh repo gets its first index before
  // the first question is asked.
  if (AUTO_INDEX) {
    setTimeout(() => {
      call(["index"], 120_000).catch(() => {
        /* indexing is best-effort; doctor reports the state */
      })
    }, 2_000)
  }

  return {
    "experimental.chat.system.transform": async (_input, output) => {
      if (!PROTOCOL_ENABLED) return
      output.system.push(PROTOCOL)
    },

    tool: {
      hermes_pack: tool({
        description:
          "Plugin-local equivalent of hermes_context (use it when the Hermes MCP server is not configured). One-call, budgeted context pack: best code chunks for a question plus measured used/baseline tokens and savings.",
        args: {
          query: tool.schema.string().describe("The question, verbatim"),
          budget_tokens: tool.schema
            .number()
            .optional()
            .describe(`Token budget for returned code (default ${CONTEXT_BUDGET})`),
        },
        async execute(args) {
          const budget = String(args.budget_tokens ?? CONTEXT_BUDGET)
          const { stdout } = await call(["context", args.query, "--budget", budget])
          return stdout
        },
      }),

      hermes_f2b_report: tool({
        description:
          "Summarise the file-to-buffer ledger for this machine: how many tokens were pulled into context, and how much Hermes context replaced.",
        args: {},
        async execute() {
          try {
            const { stdout } = await call(["stats"], 15_000)
            return stdout
          } catch (e) {
            return `hermes stats failed: ${e instanceof Error ? e.message : String(e)}`
          }
        },
      }),
    },

    "tool.execute.before": async (input, output) => {
      if (!READ_GUARD || input.tool !== "read") return
      const rawPath: string | undefined = output.args?.filePath ?? output.args?.path
      if (!rawPath || output.args?.limit || output.args?.offset) return
      const filePath = isAbsolute(rawPath) ? rawPath : join(projectDir, rawPath)
      try {
        const info = await stat(filePath)
        if (info.size <= READ_GUARD_BYTES) return
        output.args.limit = READ_GUARD_LINES
        await record({
          event: "read_guard",
          session: input.sessionID,
          project: projectDir,
          file: filePath,
          bytes: info.size,
          returned_limit: READ_GUARD_LINES,
        })
      } catch {
        // Not a local file (or not readable): let the read tool handle it.
      }
    },

    "tool.execute.after": async (input, output) => {
      if (!["read", "grep", "bash"].includes(input.tool)) return
      const bytes = Buffer.byteLength(output.output ?? "", "utf8")
      if (bytes === 0) return
      await record({
        event: "tool_output",
        session: input.sessionID,
        project: projectDir,
        tool: input.tool,
        bytes,
        tokens: tokensOf(output.output ?? ""),
        file: input.args?.filePath ?? input.args?.path ?? null,
      })
    },
  }
}

// OpenCode loaders accept either a named `Plugin` export or a default export;
// provide both so the file works under either convention.
export const HermesFlowPlugin = hermesFlow
export default hermesFlow
