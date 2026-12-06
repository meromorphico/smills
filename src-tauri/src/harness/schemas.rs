use serde_json::{json, Value};

use super::prompt::PromptProfile;
use super::subagents::SubagentAccess;

pub fn get_tools_definition(
    is_code: bool,
    web_search_enabled: bool,
    profile: PromptProfile,
    subagent_access: Option<SubagentAccess>,
    is_flock_worker: bool,
    enabled_tools: Option<&[String]>,
) -> Value {
    let mut defs: Vec<Value> = match subagent_access {
        Some(SubagentAccess::ReadOnly) => {
            let mut v = vec![
                calculator_tool(profile),
                glob_tool(profile),
                grep_tool(profile),
                list_dir_tool(profile),
                read_file_tool(profile),
                read_skill_tool(profile),
            ];
            if is_flock_worker {
                v.push(flock_worker_status_tool(profile));
                v.push(flock_wait_tool(profile));
                v.push(post_message_tool(profile));
                v.push(read_board_tool(profile));
            }
            v
        }
        Some(SubagentAccess::Verify) => {
            let mut v = vec![
                calculator_tool(profile),
                glob_tool(profile),
                grep_tool(profile),
                list_dir_tool(profile),
                read_file_tool(profile),
                read_process_tool(profile),
                read_skill_tool(profile),
                run_command_tool(profile),
                stop_process_tool(profile),
            ];
            if is_flock_worker {
                v.push(flock_worker_status_tool(profile));
                v.push(flock_wait_tool(profile));
                v.push(post_message_tool(profile));
                v.push(read_board_tool(profile));
            }
            v
        }
        Some(SubagentAccess::Full) => {
            let mut v = vec![
                calculator_tool(profile),
                edit_file_tool(profile),
                glob_tool(profile),
                grep_tool(profile),
                list_dir_tool(profile),
                patch_lines_tool(profile),
                read_file_tool(profile),
                read_process_tool(profile),
                read_skill_tool(profile),
                run_command_tool(profile),
                stop_process_tool(profile),
                write_file_tool(profile),
            ];
            if is_flock_worker {
                v.push(flock_worker_status_tool(profile));
                v.push(flock_wait_tool(profile));
                v.push(post_message_tool(profile));
                v.push(read_board_tool(profile));
            }
            v
        }
        None if is_code => {
            vec![
                ask_user_tool(profile),
                calculator_tool(profile),
                close_subagent_tool(profile),
                edit_file_tool(profile),
                flock_tool(profile),
                flock_wait_tool(profile),
                glob_tool(profile),
                grep_tool(profile),
                list_dir_tool(profile),
                message_subagent_tool(profile),
                patch_lines_tool(profile),
                post_message_tool(profile),
                read_board_tool(profile),
                read_file_tool(profile),
                read_process_tool(profile),
                read_skill_tool(profile),
                run_command_tool(profile),
                spawn_subagent_tool(profile),
                stop_process_tool(profile),
                todo_write_tool(profile),
                write_file_tool(profile),
            ]
        }
        None => vec![calculator_tool(profile)],
    };

    if web_search_enabled {
        defs.push(web_fetch_tool(profile));
        defs.push(web_search_tool(profile));
        defs.push(web_search_multi_tool(profile));
    }

    if subagent_access.is_none() && !is_code {
        if let Some(allowed) = enabled_tools {
            defs.retain(|tool| {
                let name = tool
                    .pointer("/function/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                allowed.iter().any(|a| a == name)
            });
        }
    }

    defs.sort_by(|a, b| {
        let na = a.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });

    Value::Array(defs)
}

fn desc(profile: PromptProfile, full: &str, compact: &str) -> String {
    match profile {
        PromptProfile::Full => full.to_string(),
        PromptProfile::Compact => compact.to_string(),
    }
}

fn calculator_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "calculator",
            "description": desc(p,
                "Evaluate complex, multi-digit, or large arithmetic expressions with high precision (i128/f64). Only use for non-trivial calculations, never for trivial math like 2+2.",
                "Evaluate complex arithmetic expressions precisely."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "expression": { "type": "string", "description": "Arithmetic expression to evaluate." }
                },
                "required": ["expression"]
            }
        }
    })
}

fn edit_file_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "edit_file",
            "description": desc(p,
                "CRITICAL: Always output 'path' FIRST. Surgically modify an existing file by replacing a unique snippet ('old_str') with 'new_str'. Uses resilient 9-tier matching (exact, trimmed, indentation-flexible, whitespace-normalized, block anchors) while preserving the file's original CRLF/LF line endings and trailing newline. Keep 'old_str' minimal (changed lines + 1-2 unique anchor lines). Set 'replace_all': true only when intentionally replacing every occurrence across the file.",
                "Always put 'path' FIRST. Replace a unique 'old_str' snippet with 'new_str' in an existing file. Preserves line endings. Set 'replace_all': true to replace all occurrences."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path relative to project root (output FIRST)." },
                    "old_str": { "type": "string", "description": "Minimal existing text snippet to find and replace. Must be non-empty and unique unless replace_all is true." },
                    "new_str": { "type": "string", "description": "Replacement text. Pass empty string to delete old_str." },
                    "replace_all": { "type": "boolean", "description": "Optional: replace every exact occurrence in the file (default false)." }
                },
                "required": ["path", "old_str", "new_str"]
            }
        }
    })
}

fn glob_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "glob",
            "description": desc(p,
                "Fast file discovery by glob pattern (e.g. '**/*.svelte', 'src-tauri/**/*.rs', '*.toml'). Automatically respects .gitignore and skips build/dependency directories (.git, node_modules, target, dist, .venv). Results are sorted by most recently modified first.",
                "Find files matching a glob pattern (e.g. '**/*.rs', '*.svelte'). Respects .gitignore, newest first."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Glob pattern such as '**/*.ts', 'src/**/*.svelte', or '*.json'." },
                    "sub_path": { "type": "string", "description": "Optional subdirectory relative to project root (default '.')." },
                    "max_results": { "type": "integer", "description": "Optional result cap (default 100, max 300)." }
                },
                "required": ["pattern"]
            }
        }
    })
}

fn grep_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "grep",
            "description": desc(p,
                "Fast regex text search across workspace files (ripgrep-style). Respects .gitignore, skips binaries and dependency folders, and truncates minified lines. Falls back to literal search if regex syntax is invalid. Prefer this over shell grep/findstr.",
                "Search file contents with regex (or literal). Respects .gitignore, returns path:line matches."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Regex or literal search pattern." },
                    "sub_path": { "type": "string", "description": "Optional directory or file path to restrict search (default '.')." },
                    "include": { "type": "string", "description": "Optional filename glob filter, e.g. '*.rs' or '*.svelte'." },
                    "case_insensitive": { "type": "boolean", "description": "Optional: ignore case (default true)." },
                    "context_lines": { "type": "integer", "description": "Optional lines of surrounding context (0..3, default 0)." }
                },
                "required": ["pattern"]
            }
        }
    })
}

fn list_dir_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "list_dir",
            "description": desc(p,
                "List files and folders inside a project directory with file sizes and optional tree depth (1..3). Skips noisy build/VCS directories unless show_hidden is true.",
                "List files and subfolders in a directory (optional depth 1..3)."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory path relative to project root. Use '.' for root." },
                    "depth": { "type": "integer", "description": "Optional recursion depth 1..3 (default 1)." },
                    "show_hidden": { "type": "boolean", "description": "Optional: include dotfiles (default false)." }
                },
                "required": ["path"]
            }
        }
    })
}

fn patch_lines_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "patch_lines",
            "description": desc(p,
                "CRITICAL: Always output 'path' FIRST. Replace a 1-based inclusive line range (start_line..end_line) using line numbers and optional 2-char hex hashes shown by read_file (e.g. '14:a3 | ...'). Reliable fallback when whitespace or escaping makes edit_file fail. Pass empty new_content to delete the line range.",
                "Always put 'path' FIRST. Replace 1-based lines start_line..end_line using optional 2-char hashes from read_file."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path relative to project root (output FIRST)." },
                    "start_line": { "type": "integer", "description": "1-based start line number." },
                    "end_line": { "type": "integer", "description": "1-based end line number (inclusive)." },
                    "start_hash": { "type": "string", "description": "Optional 2-char hex hash of start_line from read_file." },
                    "end_hash": { "type": "string", "description": "Optional 2-char hex hash of end_line from read_file." },
                    "new_content": { "type": "string", "description": "Replacement lines (empty string deletes the range)." }
                },
                "required": ["path", "start_line", "end_line", "new_content"]
            }
        }
    })
}

fn read_file_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "read_file",
            "description": desc(p,
                "Read a workspace file with 1-based line numbers and 2-char line hashes ('  14:a3 | code'). Tracks file state for stale-read protection. Prefer this over shell cat/Get-Content. Use start_line/end_line for large files.",
                "Read a file with line numbers and 2-char hashes. Supports optional start_line/end_line."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path relative to the project root (or artifact path returned by run_command)." },
                    "start_line": { "type": "integer", "description": "Optional 1-based first line (inclusive)." },
                    "end_line": { "type": "integer", "description": "Optional 1-based last line (inclusive)." }
                },
                "required": ["path"]
            }
        }
    })
}

fn read_process_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "read_process",
            "description": desc(p,
                "Read output logs and running/exited status of a background process started via run_command(background: true). Use only_new: true (default) to stream incremental output, or false to read the last tail_lines.",
                "Check status and logs of a background process by process_id."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "process_id": { "type": "string", "description": "Process ID returned by run_command (e.g. 'proc_1')." },
                    "only_new": { "type": "boolean", "description": "Optional: return only unread output since last check (default true)." },
                    "tail_lines": { "type": "integer", "description": "Optional: when only_new is false, return last N lines (default 80)." }
                },
                "required": ["process_id"]
            }
        }
    })
}

fn run_command_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "run_command",
            "description": desc(p,
                "Execute a shell command inside the project root (PowerShell UTF-8 on Windows, bash/sh on Unix). ALWAYS provide a crisp 3-6 word 'description' summarizing the command intent (e.g. 'Run frontend build', 'Build Tauri .exe installer') — it is displayed cleanly in the UI instead of raw shell syntax. Set 'background': true for dev servers or long-running daemons.",
                "Run a shell command in project root. Always include a short 3-6 word 'description' for the UI. Set background: true for servers."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "description": { "type": "string", "description": "Short 3-6 word human-readable summary of what this command does (e.g. 'Run frontend build', 'Check Rust compilation'). Output FIRST." },
                    "command": { "type": "string", "description": "Shell command line to execute." },
                    "background": { "type": "boolean", "description": "Optional: run in background for dev servers/watchers (default false)." },
                    "wait_ms": { "type": "integer", "description": "Optional (background mode): ms to wait for initial output (default 2500, max 15000)." },
                    "timeout_secs": { "type": "integer", "description": "Optional (foreground mode): idle timeout in seconds (default 120, max 300)." }
                },
                "required": ["description", "command"]
            }
        }
    })
}

fn stop_process_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "stop_process",
            "description": desc(p,
                "Terminate a background process and its entire child process tree (freeing ports cleanly). Always stop temporary dev servers you started for verification before completing your turn.",
                "Terminate a background process and its child tree by process_id."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "process_id": { "type": "string", "description": "Process ID returned by run_command (e.g. 'proc_1')." }
                },
                "required": ["process_id"]
            }
        }
    })
}

fn todo_write_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "todo_write",
            "description": desc(p,
                "Create and update a structured execution checklist ONLY for genuinely complex, multi-part engineering tasks (3+ distinct phases or multi-file/cross-layer changes). SKIP todo_write for simple tasks: single-file edits, quick fixes, project exploration, delegating a single task to a subagent, or Q&A. Statuses: 'pending', 'in_progress', 'paused', 'completed', 'skipped'.",
                "Execution checklist ONLY for complex multi-file or 3+ phase tasks. SKIP for simple edits, exploration, single subagent delegation, or Q&A."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "todos": {
                        "type": "array",
                        "description": "Full updated checklist of tasks.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "content": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "paused", "completed", "skipped"] }
                            },
                            "required": ["id", "content", "status"]
                        }
                    }
                },
                "required": ["todos"]
            }
        }
    })
}

fn write_file_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "write_file",
            "description": desc(p,
                "CRITICAL: Always output 'path' FIRST before 'content'. Create a new file or intentionally overwrite/append to a file. Automatically creates parent directories. For existing non-empty files in Code mode, read the file with read_file first or prefer edit_file / patch_lines.",
                "Always put 'path' FIRST. Create a new file or overwrite/append content. Prefer edit_file for existing files."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "File path relative to project root (output FIRST)." },
                    "content": { "type": "string", "description": "Complete file content to write or append." },
                    "append": { "type": "boolean", "description": "Optional: append to end of existing file instead of overwriting." }
                },
                "required": ["path", "content"]
            }
        }
    })
}

fn web_search_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "web_search",
            "description": desc(p,
                "Search the web for current documentation, library versions, news, or error solutions using one focused query.",
                "Search the web for a single focused query."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Short, precise search query keywords." }
                },
                "required": ["query"]
            }
        }
    })
}

fn web_search_multi_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "web_search_multi",
            "description": desc(p,
                "Run 2 to 5 distinct web search queries in parallel for broad research.",
                "Run 2-5 distinct web search queries in parallel."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "queries": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "2 to 5 distinct short search queries."
                    }
                },
                "required": ["queries"]
            }
        }
    })
}

fn web_fetch_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "web_fetch",
            "description": desc(p,
                "Fetch and extract readable text from a specific https:// URL.",
                "Fetch readable text from an https:// URL."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "url": { "type": "string", "description": "Full https:// URL to fetch." }
                },
                "required": ["url"]
            }
        }
    })
}

fn ask_user_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "ask_user",
            "description": desc(p,
                "Pause execution and ask the user ONE short, precise clarifying question with 2 to 5 concrete, mutually exclusive choices. CRITICAL RULES: (1) NEVER write the question, numbered choice list, or 'which option would you like?' text in chat before or alongside calling `ask_user` — invoke `ask_user` directly with ZERO duplicated question prose (the UI panel IS the question). (2) The UI AUTOMATICALLY appends a dedicated built-in custom text input row whenever `allow_custom` is true — NEVER include a generic 'Other', 'Custom', 'Manual input', or 'None of the above' item inside `options`. (3) Use ONLY for genuine UX, design, architecture, or behavior ambiguities; never ask about trivial details. Match the user's language in `question` and `options`.",
                "Pause and ask ONE concise clarifying question with 2-5 concrete choices. CRITICAL: (1) NEVER write the question or numbered options as chat text before calling `ask_user` — call the tool directly. (2) NEVER include an 'Other' or 'Custom' option in `options` — UI adds a custom input automatically. Match the user's language."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "question": {
                        "type": "string",
                        "description": "One short, direct question (under 100 chars) in the user's language."
                    },
                    "options": {
                        "type": "array",
                        "description": "STRICTLY 2 to 5 concrete, actionable, mutually exclusive choices ONLY. NEVER add a generic 'Other', 'Custom', or freeform placeholder option — the UI renders a dedicated custom answer row automatically.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "label": {
                                    "type": "string",
                                    "description": "Concise actionable label (2-6 words)."
                                },
                                "description": {
                                    "type": "string",
                                    "description": "Short explanation or trade-off (one brief sentence)."
                                }
                            },
                            "required": ["label"]
                        }
                    },
                    "allow_custom": {
                        "type": "boolean",
                        "description": "Whether the UI renders its built-in custom answer input row below `options` (default true). NEVER duplicate a custom/other choice inside `options`."
                    }
                },
                "required": ["question", "options"]
            }
        }
    })
}

fn spawn_subagent_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "spawn_subagent",
            "description": desc(p,
                "Create and launch an isolated, persistent subagent in its own workspace tab with a fresh context window. The subagent executes your task autonomously using its own tools and returns its complete final report to you. You can omit `role` for ad-hoc tasks or specify a specialized persona/role. CRITICAL: Because the subagent starts with ZERO history from this chat, write a thorough, self-contained `task` prompt detailing the goal, relevant context/paths, constraints, and exact expected output format. Use for deep codebase exploration, focused reviews, isolated sub-tasks, or whenever the user explicitly asks to spawn a subagent.",
                "Create and run an isolated subagent with a fresh context window. Provide a descriptive `name`, optional `role`, access level ('read_only' or 'full'), and a self-contained `task` describing goal, context, and desired output format."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Short descriptive display title for the subagent (2-4 words, e.g. 'Backend API Explorer', 'Diff Security Reviewer', 'Haiku Comedian'). Output FIRST."
                    },
                    "slug": {
                        "type": "string",
                        "description": "Optional short kebab-case handle (e.g. 'backend-explorer', 'haiku-comedian'). Auto-generated from `name` if omitted."
                    },
                    "role": {
                        "type": "string",
                        "description": "Optional role or persona instructions for the subagent. Can be omitted completely for general/freeform tasks."
                    },
                    "access": {
                        "type": "string",
                        "enum": ["read_only", "full"],
                        "description": "Tool permissions for this subagent: 'read_only' (default — inspect files/search/web safely) or 'full' (can also edit files and run commands)."
                    },
                    "task": {
                        "type": "string",
                        "description": "Detailed, self-contained prompt sent to the subagent. Explicitly specify: (1) objective and relevant context/files, (2) scope & constraints, and (3) exact expected output format."
                    }
                },
                "required": ["name", "task"]
            }
        }
    })
}

fn message_subagent_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "message_subagent",
            "description": desc(p,
                "Send a follow-up message or additional instruction to an existing subagent by `subagent_id`, preserving its full conversation history and context. Returns the subagent's new reply.",
                "Send a follow-up message to an existing subagent by `subagent_id` while preserving its conversation history."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "subagent_id": {
                        "type": "string",
                        "description": "ID returned by `spawn_subagent` (e.g. 'sub_1'). Output FIRST."
                    },
                    "message": {
                        "type": "string",
                        "description": "Follow-up prompt, refinement, or question for the subagent."
                    }
                },
                "required": ["subagent_id", "message"]
            }
        }
    })
}

fn close_subagent_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "close_subagent",
            "description": desc(p,
                "Mark an existing subagent as completed ONLY when its work is completely finished and no further follow-up or user discussion with it is needed. Prefer leaving a subagent idle if you may message it again.",
                "Mark a subagent as completed ONLY when its work is 100% finished and no further follow-up is needed."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "subagent_id": {
                        "type": "string",
                        "description": "ID of the subagent to close (e.g. 'sub_1')."
                    },
                    "summary": {
                        "type": "string",
                        "description": "Optional brief note summarizing why the subagent is being closed."
                    }
                },
                "required": ["subagent_id"]
            }
        }
    })
}

fn read_skill_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "read_skill",
            "description": desc(p,
                "Load the full SKILL.md instructions (or a supporting file inside the skill directory) for a skill listed in <available_skills>.",
                "Load full SKILL.md instructions for a named skill."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Skill name (e.g. 'code-review', 'ask', 'flock')."
                    },
                    "file": {
                        "type": "string",
                        "description": "Optional relative file inside the skill folder."
                    }
                },
                "required": ["name"]
            }
        }
    })
}

fn flock_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "flock",
            "description": desc(p,
                "Manage the Smills Flock multi-agent team: set title, set mission plan, add autonomous workers with disjoint owned_paths, check status, switch a worker's model, or kill a worker.",
                "Manage Smills Flock team: title, plan, add, status, model, kill."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["title", "plan", "add", "status", "model", "kill"],
                        "description": "Flock management action."
                    },
                    "title": {
                        "type": "string",
                        "description": "Short flock title (for action='title')."
                    },
                    "goal": {
                        "type": "string",
                        "description": "Overall mission goal (for action='plan')."
                    },
                    "tasks": {
                        "type": "array",
                        "description": "Mission tasks (for action='plan').",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "member": { "type": "string" },
                                "summary": { "type": "string" },
                                "done": { "type": "boolean" }
                            },
                            "required": ["member", "summary"]
                        }
                    },
                    "name": {
                        "type": "string",
                        "description": "Worker lowercase kebab-case name (for add, model, kill)."
                    },
                    "brief": {
                        "type": "string",
                        "description": "Self-contained initial assignment posted publicly on the board (for add)."
                    },
                    "access": {
                        "type": "string",
                        "enum": ["read_only", "verify", "full"],
                        "description": "Worker permissions: 'read_only' (inspect only), 'verify' (inspect + run_command/read_process/stop_process, NO file edits), or 'full' (edit owned_paths + run commands)."
                    },
                    "start_parked": {
                        "type": "boolean",
                        "description": "When true on action='add', the worker starts asleep in waiting state with zero initial LLM call until woken by a later @mention on the board. Ideal for @verifier."
                    },
                    "owned_paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Disjoint glob patterns owned by this worker (for add)."
                    },
                    "model": {
                        "type": "string",
                        "description": "Optional model override (for add or model)."
                    }
                },
                "required": ["action"]
            }
        }
    })
}

fn flock_worker_status_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "flock",
            "description": desc(p,
                "Check current flock roster status and member states.",
                "Check flock roster status."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["status"],
                        "description": "Only 'status' is available to flock workers."
                    }
                },
                "required": ["action"]
            }
        }
    })
}

fn post_message_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "post_message",
            "description": desc(p,
                "Post a message onto the shared flock board. Use @name to wake a specific member (or @all for everyone) and optional leading tags like [done], [contract], or [issue].",
                "Post a message to the flock board (@name wakes a member)."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "text": {
                        "type": "string",
                        "description": "Message text to post on the board."
                    }
                },
                "required": ["text"]
            }
        }
    })
}

fn read_board_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "read_board",
            "description": desc(p,
                "Read board messages with sequence number greater than `since` (use 0 to read from the start).",
                "Read flock board messages after `since`."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "since": {
                        "type": "integer",
                        "description": "Return messages with seq > since."
                    }
                }
            }
        }
    })
}

fn flock_wait_tool(p: PromptProfile) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "flock_wait",
            "description": desc(p,
                "Park at zero token cost until woken by a matching board message after `since` (or a stall notice for the coordinator).",
                "Sleep until woken by a board post after `since`."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "since": {
                        "type": "integer",
                        "description": "Highest sequence number already read."
                    },
                    "mentions_only": {
                        "type": "boolean",
                        "description": "If true (default), wake only on @mention or @all. Set false to wake on any post."
                    },
                    "timeout_secs": {
                        "type": "integer",
                        "description": "Optional max wait seconds (default 120)."
                    }
                },
                "required": ["since"]
            }
        }
    })
}
