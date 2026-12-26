//! Programs that write their whole history from memory. After the secret is
//! removed they are opened again, so that what they write shows what they read.

use crate::common::{Home, secret};
use crate::has;
use crate::terminal::Terminal;

struct Interactive {
    name: &'static str,
    open: &'static str,
    history: &'static str,
    lines: &'static [&'static str],
    /// The first word of the line with the secret in the history.
    secret: &'static str,
    marker: fn(usize) -> String,
    close: &'static str,
    /// A variable that has to be set where the server of the program runs.
    needs: Option<&'static str>,
}

const PROGRAMS: [Interactive; 9] = [
    Interactive {
        name: "python3",
        open: "python3 -q",
        history: ".python_history",
        lines: &[
            "a = '\u{e9}t\u{e9} \u{65e5}'",
            "c = 'back\\\\slash'",
            "d = [1,\n2]",
        ],
        secret: "password = '<S>'",
        marker: |number| format!("print('rea' + 'dy-{number}')"),
        close: "exit()",
        needs: None,
    },
    Interactive {
        name: "node",
        open: "node",
        history: ".node_repl_history",
        lines: &[
            "a = '\u{e9}t\u{e9}'",
            "c = 'back\\\\slash'",
            "function f() {\nreturn 1\n}",
        ],
        secret: "password = '<S>'",
        marker: |number| format!("'rea' + 'dy-{number}'"),
        close: ".exit",
        needs: None,
    },
    Interactive {
        name: "sqlite3",
        open: "sqlite3",
        history: ".sqlite_history",
        lines: &[
            "select '\u{e9}t\u{e9}';",
            "select 'back\\slash \\040 x';",
            "select 1,\n2;",
        ],
        secret: "pragma key = '<S>';",
        marker: |number| format!("select 'rea' || 'dy-{number}';"),
        close: ".quit",
        needs: None,
    },
    Interactive {
        name: "redis-cli",
        open: "redis-cli",
        history: ".rediscli_history",
        lines: &["set a \"b c\"", "get a"],
        secret: "set a redis://app:<S>@cache/0",
        marker: |number| format!("echo \"rea\\x64y-{number}\""),
        close: "exit",
        needs: Some("REDIS_SERVER"),
    },
    Interactive {
        name: "valkey-cli",
        open: "valkey-cli",
        history: ".valkeycli_history",
        lines: &["set a \"b c\"", "get a"],
        secret: "set a redis://app:<S>@cache/0",
        marker: |number| format!("echo \"rea\\x64y-{number}\""),
        close: "exit",
        needs: Some("VALKEY_SERVER"),
    },
    Interactive {
        name: "psql",
        open: "psql -h 127.0.0.1 -U postgres postgres",
        history: ".psql_history",
        lines: &[
            "select '\u{e9}t\u{e9}';",
            "select 'back\\slash \\040 x';",
            "select 1,\n2;",
        ],
        secret: "alter role postgres password '<S>';",
        marker: |number| format!("select 'rea' || 'dy-{number}';"),
        close: "\\q",
        needs: Some("PSQL_SERVER"),
    },
    Interactive {
        name: "mysql",
        open: "mysql -u root",
        history: ".mysql_history",
        lines: &[
            "select '\u{e9}t\u{e9}';",
            "select 'back slash \\\\ x';",
            "select 1,\n2;",
        ],
        secret: "select aes_encrypt('a', '<S>');",
        marker: |number| format!("select concat('rea', 'dy-{number}');"),
        close: "exit",
        needs: Some("MYSQL_SERVER"),
    },
    Interactive {
        name: "mariadb",
        open: "mariadb -u root",
        history: ".mariadb_history",
        lines: &[
            "select '\u{e9}t\u{e9}';",
            "select 'back slash \\\\ x';",
            "select 1,\n2;",
        ],
        secret: "select aes_encrypt('a', '<S>');",
        marker: |number| format!("select concat('rea', 'dy-{number}');"),
        close: "exit",
        needs: Some("MARIADB_SERVER"),
    },
    Interactive {
        name: "less",
        open: "less -X notes",
        history: ".lesshst",
        lines: &["/abc", "!echo \u{e9}t\u{e9}\n"],
        secret: "!: curl -u me:<S> x\n",
        marker: |number| format!("!echo rea''dy-{number}\n"),
        close: "q",
        needs: None,
    },
];

impl Interactive {
    /// Older versions of mariadb use the name of mysql.
    fn history(&self, home: &Home) -> &'static str {
        let is_old = self.name == "mariadb" && !home.path(self.history).exists();
        if is_old {
            ".mysql_history"
        } else {
            self.history
        }
    }
}

#[test]
fn every_program_reads_the_rest_as_before() {
    for program in &PROGRAMS {
        let is_ready = program
            .needs
            .is_none_or(|name| std::env::var_os(name).is_some());
        if !is_ready || !has(program.name) {
            continue;
        }
        let home = Home::with(&[("notes", "abc\ndef\n")]);
        let secret = secret(4);
        let mut terminal = Terminal::open(&home, program.open, program.marker);
        for line in program.lines {
            terminal.enter(line);
        }
        terminal.enter(&program.secret.replace("<S>", &secret));
        terminal.enter(program.lines[0]);
        terminal.close(program.close);
        let history = program.history(&home);
        assert!(
            home.path(history).exists(),
            "{}: {:?}",
            program.name,
            home.names()
        );
        let written = home.text(history);
        assert!(written.contains(&secret), "{}: {written}", program.name);

        let run = home.run(&["remove", "--yes"]);
        assert!(
            run.stderr.contains("removed 1 command in 1 history"),
            "{}: {written}\n{}",
            program.name,
            run.stderr
        );
        let left = home.text(history);
        assert!(!left.contains(&secret), "{}: {left}", program.name);
        let lines: Vec<&str> = left.lines().collect();
        assert_eq!(
            lines.len() + 1,
            written.lines().count(),
            "{}: {left}",
            program.name
        );
        assert!(
            lines
                .iter()
                .all(|line| written.lines().any(|before| before == *line))
        );

        let mut terminal = Terminal::open(&home, program.open, program.marker);
        terminal.enter(program.lines[0]);
        terminal.close(program.close);
        let again = home.text(history);
        assert!(!again.contains(&secret), "{}: {again}", program.name);
        for line in lines {
            assert!(
                again.lines().any(|now| now == line),
                "{}: {line} is not in {again}",
                program.name
            );
        }
    }
}

#[test]
fn a_program_that_is_open_brings_them_back_and_the_exit_code_says_so() {
    if !has("python3") {
        return;
    }
    let program = &PROGRAMS[0];
    let home = Home::with(&[(program.history, &format!("password = '{}'\n1\n", secret(1)))]);
    let terminal = Terminal::open(&home, program.open, program.marker);
    let run = home.run(&["remove", "--yes", "--quiet"]);
    assert_eq!(run.code, Some(4), "{}", run.stderr);
    assert!(
        run.stderr.contains("Close it and remove them again"),
        "{}",
        run.stderr
    );
    terminal.close(program.close);
    let run = home.run(&["remove", "--yes", "--quiet"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert!(!home.text(program.history).contains(&secret(1)));
}
