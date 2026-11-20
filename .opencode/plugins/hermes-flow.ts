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
 *   2. a `hermes_pack` tool that does not depend on the MCP server being up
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
 *
 * Migrated to the OpenCode v2 plugin API (`{ id, setup }`), which replaced the
 * v1 `async (input) => hooks` shape. The file deliberately imports nothing from
 * `@opencode/plugin`: it is loaded by discovery from several checkouts, and a
 * bare import only resolves where that package happens to be installed.
 */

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

/* ── Minimal structural types for the v2 plugin runtime ──────────────────────
 *
 * Declared locally so the file stays loadable without `@opencode/plugin` on the
 * module path. Shapes mirror `@opencode/plugin`'s promise adapter.
 */

type ToolResult = { content?: string; metadata?: Record<string, unknown> }

type ToolInfo = {
  name: string
  description: string
  input: unknown
  execute: (input: any, context: any) => Promise<ToolResult>
}

type ToolEditor = {
  get(id: string): (ToolInfo & { execute: (input: any, context: any) => Promise<ToolResult> }) | undefined
  add(tool: ToolInfo): void
  update(id: string, update: (tool: ToolInfo) => void): void
}

type Registration = { dispose: () => Promise<void> }

type ToolHookEvent = {
  tool: string
  sessionID: string
  input: unknown
  status: "completed" | "error"
  result?: { content?: unknown }
  error?: { message?: string }
}

type SessionContextEvent = { system: Array<{ type: "text"; text: string }> }

type PluginContext = {
  location?: { directory?: string }
  tool: {
    transform: (callback: (editor: ToolEditor) => void) => Promise<Registration>
    hook: (name: "execute.after", callback: (event: ToolHookEvent) => Promise<void> | void) => Promise<Registration>
  }
  session: {
    hook: (name: "context", callback: (event: SessionContextEvent) => Promise<void> | void) => Promise<Registration>
  }
}

/** The model-visible text of a finished tool call, across the v2 result shapes. */
const resultText = (event: ToolHookEvent): string => {
  if (event.status !== "completed") return event.error?.message ?? ""
  const content = event.result?.content
  if (typeof content === "string") return content
  if (Array.isArray(content)) {
    return content.map((part: { text?: string }) => part?.text ?? "").join("\n")
  }
  return ""
}

const argsOf = (event: ToolHookEvent): Record<string, unknown> => {
  const input = event.input
  return (input && typeof input === "object" ? input : {}) as Record<string, unknown>
}

// OpenCode loaders accept either a named `Plugin` export or a default export;
// provide both so the file works under either convention.
export const HermesFlowPlugin = {
  id: "hermes-flow",

  async setup(ctx: PluginContext) {
    // Every Hermes call is project-scoped: the CLI resolves the git root from
    // its cwd. Without this the plugin would index/answer for whatever directory
    // OpenCode happened to be started from, not the repo being worked on.
    const projectDir = ctx.location?.directory || process.cwd()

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

    // ── Tools ───────────────────────────────────────────────────────────────
    // The v1 `tool` map is one transform in v2. The read guard needs to rewrite
    // the `read` call's arguments, and the v2 `execute.before` hook is
    // read-only, so the guard wraps the tool's execute instead.
    await ctx.tool.transform((editor) => {
      editor.add({
        name: "hermes_pack",
        description:
          "Plugin-local equivalent of hermes_context (use it when the Hermes MCP server is not configured). One-call, budgeted context pack: best code chunks for a question plus measured used/baseline tokens and savings.",
        input: {
          type: "object",
          properties: {
            query: { type: "string", description: "The question, verbatim" },
            budget_tokens: {
              type: "number",
              description: `Token budget for returned code (default ${CONTEXT_BUDGET})`,
            },
          },
          required: ["query"],
          additionalProperties: false,
        },
        async execute(args) {
          const budget = String(args?.budget_tokens ?? CONTEXT_BUDGET)
          const { stdout } = await call(["context", String(args?.query ?? ""), "--budget", budget])
          return { content: stdout }
        },
      })

      editor.add({
        name: "hermes_f2b_report",
        description:
          "Summarise the file-to-buffer ledger for this machine: how many tokens were pulled into context, and how much Hermes context replaced.",
        input: { type: "object", properties: {}, additionalProperties: false },
        async execute() {
          try {
            const { stdout } = await call(["stats"], 15_000)
            return { content: stdout }
          } catch (e) {
            return { content: `hermes stats failed: ${e instanceof Error ? e.message : String(e)}` }
          }
        },
      })

      if (!READ_GUARD) return
      const read = editor.get("read")
      if (!read) {
        console.warn("[hermes-flow] HERMES_READ_GUARD set but the read tool is not registered; guard skipped")
        return
      }

      editor.update("read", (tool) => {
        const inner = tool.execute
        tool.execute = async (input, context) => {
          const args = input as { filePath?: string; path?: string; limit?: number; offset?: number } | undefined
          const rawPath = args?.filePath ?? args?.path
          if (rawPath && !args?.limit && !args?.offset) {
            const filePath = isAbsolute(rawPath) ? rawPath : join(projectDir, rawPath)
            try {
              const info = await stat(filePath)
              if (info.size > READ_GUARD_BYTES) {
                args.limit = READ_GUARD_LINES
                await record({
                  event: "read_guard",
                  project: projectDir,
                  file: filePath,
                  bytes: info.size,
                  returned_limit: READ_GUARD_LINES,
                })
              }
            } catch {
              // Not a local file (or not readable): let the read tool handle it.
            }
          }
          return inner(input, context)
        }
      })
    })

    // ── Protocol injection ──────────────────────────────────────────────────
    // Replaces the v1 `experimental.chat.system.transform` hook: v2 hands the
    // assembled request to `session.hook("context")` and lets it mutate `system`.
    const registrations: Registration[] = []
    if (PROTOCOL_ENABLED) {
      registrations.push(
        await ctx.session.hook("context", (event) => {
          event.system.push({ type: "text", text: PROTOCOL })
        }),
      )
    }

    // ── Ledger ──────────────────────────────────────────────────────────────
    // Replaces the v1 `tool.execute.after` hook. The v2 event carries the call's
    // input plus either a completed result or an error.
    registrations.push(
      await ctx.tool.hook("execute.after", async (event) => {
        if (!["read", "grep", "bash"].includes(event.tool)) return
        const text = resultText(event)
        const bytes = Buffer.byteLength(text, "utf8")
        if (bytes === 0) return
        const args = argsOf(event)
        await record({
          event: "tool_output",
          session: event.sessionID,
          project: projectDir,
          tool: event.tool,
          bytes,
          tokens: tokensOf(text),
          file: args.filePath ?? args.path ?? null,
        })
      }),
    )

    return async () => {
      for (const registration of registrations) {
        await registration.dispose().catch(() => {})
      }
    }
  },
}

export default HermesFlowPlugin
