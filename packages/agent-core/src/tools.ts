/**
 * The tool contract shared by the in-app agent and the MCP server.
 *
 * Three properties of this design are load-bearing:
 *
 * 1. **`capability` is assigned here, not by the model.** It is a constant on
 *    the registered tool. A model that calls a tool named `read_note` with an
 *    argument claiming `"capability": "mutate"` changes nothing: the registry
 *    looks the tool up by name and reads the capability off the registration.
 *
 * 2. **`paths` is derived from validated arguments.** The policy engine is
 *    handed the exact vault-relative paths a call will touch, computed from the
 *    parsed arguments rather than from anything the model wrote in prose.
 *
 * 3. **Authorisation is not here at all.** `run` is called only after the host
 *    has returned {@link Decision} `allow`, and the host decides in Rust. A tool
 *    cannot authorise itself, and there is no code path in this package that
 *    turns a deny into a run.
 */
import type { ToolCapability } from '@notebrowse/shared-types';

/**
 * A JSON Schema object, as sent to providers and to MCP clients.
 *
 * Left structurally open because both wire formats accept vendor keywords, but
 * every NoteBrowse tool ships a schema with `type: 'object'` at the root.
 */
export interface ToolSchema {
  name: string;
  description: string;
  inputSchema: JsonSchema;
}

export interface JsonSchema {
  type: 'object';
  properties: Record<string, JsonSchemaProperty>;
  required?: string[];
  additionalProperties?: boolean;
  [key: string]: unknown;
}

export interface JsonSchemaProperty {
  type?: 'string' | 'number' | 'integer' | 'boolean' | 'array' | 'object';
  description?: string;
  enum?: readonly string[];
  items?: JsonSchemaProperty;
  properties?: Record<string, JsonSchemaProperty>;
  required?: string[];
  default?: unknown;
  [key: string]: unknown;
}

/** What a tool is given when it runs. */
export interface ToolContext<THost = unknown> {
  /** The privileged command surface. See `host.ts`. */
  host: THost;
  vaultId: string;
  /** Aborted when the user cancels the turn. */
  signal: AbortSignal;
}

/** What a tool hands back to the loop. */
export interface ToolOutcome {
  /** Rendered for the model. Vault text inside it is `<document>`-wrapped. */
  content: string;
  isError: boolean;
  /** Structured payload for the tool card, never sent to the provider. */
  display?: unknown;
}

export interface AgentTool<TArgs = unknown, THost = unknown> {
  readonly name: string;
  /** Shown on the tool card. */
  readonly title: string;
  readonly description: string;
  /**
   * Fixed at registration. The model does not supply it and cannot change it.
   */
  readonly capability: ToolCapability;
  readonly inputSchema: JsonSchema;
  /**
   * Validate raw arguments off the wire. Throws on anything that does not fit;
   * a throw becomes a tool error, never a run.
   */
  parse(raw: unknown): TArgs;
  /**
   * Vault-relative paths this call would touch, for the policy engine. Read
   * tools return the paths they read so the audit log is complete.
   */
  paths(args: TArgs): string[];
  /** One line for the tool card, e.g. `Read Projects/Roadmap.md`. */
  describe(args: TArgs): string;
  run(args: TArgs, ctx: ToolContext<THost>): Promise<ToolOutcome>;
}

/**
 * The set of tools a session may call.
 *
 * Names are unique and immutable once registered; re-registering a name is a
 * programming error rather than an override, so a later `register` cannot
 * quietly swap a read tool for a mutating one.
 */
export class ToolRegistry<THost = unknown> {
  readonly #tools = new Map<string, AgentTool<never, THost>>();

  register<TArgs>(tool: AgentTool<TArgs, THost>): this {
    if (this.#tools.has(tool.name)) {
      throw new Error(`Tool ${tool.name} is already registered.`);
    }
    this.#tools.set(tool.name, tool as unknown as AgentTool<never, THost>);
    return this;
  }

  get(name: string): AgentTool<never, THost> | undefined {
    return this.#tools.get(name);
  }

  has(name: string): boolean {
    return this.#tools.has(name);
  }

  list(): AgentTool<never, THost>[] {
    return [...this.#tools.values()];
  }

  /** The schemas to send to the provider, in registration order. */
  schemas(): ToolSchema[] {
    return this.list().map((t) => ({
      name: t.name,
      description: t.description,
      inputSchema: t.inputSchema,
    }));
  }

  /**
   * The subset a given permission mode can usefully offer.
   *
   * This is a UI and prompt-shaping convenience — it keeps read-only sessions
   * from advertising tools that would only ever be denied — and never the
   * authorisation itself: a call to a filtered-out tool is still refused by the
   * host, not merely absent from the list.
   */
  forCapabilities(allowed: readonly ToolCapability[]): AgentTool<never, THost>[] {
    return this.list().filter((t) => allowed.includes(t.capability));
  }
}
