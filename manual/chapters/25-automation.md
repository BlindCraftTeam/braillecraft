# Chapter 25. Macros, Commands and AI Agents

This chapter is for work that repeats: the same change in many documents, or many files to translate. You can skip it if you do not need it.

## Macros

<!-- index: macros; Python -->
A macro is a small program in the Python language that changes the document you are in. BrailleCraft brings its own Python, so nothing else has to be installed.

1. Make a folder named `Macros` in your BrailleCraft settings folder.
2. In it, make a file named `__init__.py` with the macro.
3. Start BrailleCraft again. The macro is now in a new menu, **Macro**.

Table: Where the settings folder is
| System | Folder |
|--|-----|
| Windows | `%APPDATA%\BrailleCraft` |
| Mac | `Library/Application Support/BrailleCraft` in your home folder |
| Linux | `.config/BrailleCraft` in your home folder |

This macro corrects a typing mistake in the whole document:

```
import braillecraft

def fix_teh():
    doc = braillecraft.get_topmost_doc()
    if doc is not None and doc.is_print:
        doc.content = doc.content.replace("teh ", "the ")

braillecraft.register_macro("Fix Teh", fix_teh)
```

Everything a macro changes in the text is one step for **Edit, Undo**. The help page *The Macro menu* describes all that a macro can use.

> **Warning.** A macro can do anything a program can do on your computer. Install only macros from people you trust.

## Translating from the command line

<!-- index: command line; translating!many files -->
The program `braillecraft-desktop` can do its work without opening its window. An option holds for the files that come after it. `/help` shows them all. This line translates a print document and saves the braille:

```
braillecraft-desktop /brf:chapter1.brf chapter1.dxp
```

Table: Options for the command line
| Option | What it does |
|----|-------|
| `/brf:FILE` | Saves formatted braille |
| `/pdf:FILE` | Saves a PDF |
| `/prf:FILE` | Saves formatted text |
| `/lbf:FILE` | Saves refreshable braille |
| `/ebrl=FILE` | Saves an eBraille book |
| `/print` | Prints the document |
| `/braille:SETUP` | Embosses it with the embosser setup of that name |
| `/copies:2` | Makes that many copies |
| `/template:NAME` | Uses this template for files of other kinds |
| `/pagesize:25x40` | Sets 25 lines of 40 cells |

## Working with an AI agent

<!-- index: AI agents; MCP server; Global menu!MCP Server -->
An AI agent can use BrailleCraft through the Model Context Protocol, MCP. It can open files, translate, check pages and save the results, while you say in plain words what you need.

The program folder has `braillecraft-cli` for this. Add it to your agent as an MCP server with the command `braillecraft-cli mcp`. The agent then works by itself, apart from your open window.

To let the agent work on the documents you have open, choose **Global, MCP Server**, check **Run the MCP server now** and choose **OK**. The message that follows gives the command for the agent.

![The MCP Server dialog. It says that an AI agent works on the open documents through braillecraft-cli, and that the server listens on this computer only. Below are the check box Run the MCP server now, the Port, 7991, the check box Start the server when BrailleCraft starts, and the line Not running.](../images/mcp-server.png "Global, MCP Server")

Only programs you run on this computer can reach the server. Each change an agent makes is one step for **Edit, Undo**. The agent's own company may see the text of your documents, so think about what you share.
