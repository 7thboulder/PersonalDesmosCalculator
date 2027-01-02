//! Splits the LaTeX that MathQuill produces into tokens.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    /// A single letter, or a Greek letter or constant spelled as a command
    /// (`\theta` becomes `theta`).
    Letter(String),
    /// A named operator: `\sin` or `\operatorname{floor}`.
    OpName(String),
    Frac,
    /// `\binom{n}{k}`: n choose k.
    Binom,
    Sqrt,
    LParen,
    RParen,
    AbsOpen,
    AbsClose,
    /// A bare `|` that MathQuill did not mark as left or right.
    Pipe,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    /// `\left\{` and `\right\}`, used by piecewise definitions.
    LCurly,
    RCurly,
    Plus,
    Minus,
    Mul,
    Div,
    Caret,
    Underscore,
    Comma,
    Colon,
    Bang,
    Prime,
    Dots,
    /// `.` before a letter, as in `p.x`.
    Dot,
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
    Sum,
    Prod,
    Int,
    /// `\lim`, as in `\lim_{x\to 0^+}`.
    Lim,
    /// `\to`, which makes an action.
    Arrow,
    /// `\sim` (typed `~`), which makes a regression.
    Tilde,
    /// Text, typed with `$`, naming a unit or constant: `\text{km/h}`.
    Unit(String),
    /// Text that converts the answer: `\text{in km}`.
    UnitTarget(String),
    /// `\begin{bmatrix}` and `\end{bmatrix}`, around a matrix typed in
    /// place, with `&` between its entries and `\\` between its rows.
    MatrixOpen,
    MatrixClose,
    Amp,
    RowBreak,
    /// `\times` and `\cdot` while Solve reads vectors: the cross and dot
    /// products, which are otherwise both a product.
    Cross,
    VDot,
    /// A number system written `\mathbb{R}` (or pasted as ℝ): the letter.
    NumSet(char),
    /// `\in` and `\notin`.
    In,
    NotIn,
    /// `\subset`, `\subseteq`, `\subsetneq`, `\supset`, `\supseteq`,
    /// `\supsetneq` and their negations: whether it is a superset, whether
    /// equality is allowed, whether strict, and whether negated.
    Subset(SubsetRel),
    /// `\cup`, `\cap` and `\setminus`, between lists.
    Cup,
    Cap,
    SetMinus,
    /// `\varnothing`: the empty list.
    EmptySet,
    /// Logic: `\forall`, `\exists` (and `\exists!`), `\nexists`, `\neg`,
    /// `\wedge`, `\vee`, `\oplus`, `\Rightarrow`, `\Leftarrow` and
    /// `\Leftrightarrow`.
    ForAll,
    Exists,
    ExistsOne,
    NExists,
    Not,
    And,
    Or,
    Xor,
    Implies,
    ImpliedBy,
    Iff,
    /// A bare `\mid` (|), as in a set builder or `a \mid b`.
    Divides,
    NotDivides,
    /// `\%`: a percent, so 15\% is 0.15 (and 15\% of 80 is 12).
    Percent,
    /// A command this calculator does not understand yet.
    Unsupported(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubsetRel {
    pub superset: bool,
    pub or_equal: bool,
    pub proper: bool,
    pub negated: bool,
}

/// The number-system letters typed or pasted as characters.
const NUMSET_CHARS: &[(char, char)] = &[
    ('ℕ', 'N'),
    ('ℤ', 'Z'),
    ('ℚ', 'Q'),
    ('ℝ', 'R'),
    ('ℂ', 'C'),
    ('ℙ', 'P'),
    ('ℍ', 'H'),
    ('𝔸', 'A'),
    ('𝕀', 'I'),
    ('𝕆', 'O'),
    ('𝔽', 'F'),
];

/// Proof symbols typed or pasted as characters.
fn symbol_char(c: char) -> Option<Tok> {
    let sub = |superset, or_equal, proper, negated| {
        Tok::Subset(SubsetRel {
            superset,
            or_equal,
            proper,
            negated,
        })
    };
    Some(match c {
        '∈' => Tok::In,
        '∉' => Tok::NotIn,
        '∪' => Tok::Cup,
        '∩' => Tok::Cap,
        '∖' => Tok::SetMinus,
        '∅' => Tok::EmptySet,
        '∀' => Tok::ForAll,
        '∃' => Tok::Exists,
        '∄' => Tok::NExists,
        '¬' => Tok::Not,
        '∧' => Tok::And,
        '∨' => Tok::Or,
        '⊕' => Tok::Xor,
        '⇒' => Tok::Implies,
        '⇐' => Tok::ImpliedBy,
        '⇔' => Tok::Iff,
        '∣' => Tok::Divides,
        '∤' => Tok::NotDivides,
        '⊂' => sub(false, false, false, false),
        '⊆' => sub(false, true, false, false),
        '⊊' => sub(false, false, true, false),
        '⊄' => sub(false, false, false, true),
        '⊈' => sub(false, true, false, true),
        '⊃' => sub(true, false, false, false),
        '⊇' => sub(true, true, false, false),
        '⊋' => sub(true, false, true, false),
        '≤' => Tok::Le,
        '≥' => Tok::Ge,
        _ => {
            let (_, l) = NUMSET_CHARS.iter().find(|(u, _)| *u == c)?;
            Tok::NumSet(*l)
        }
    })
}

pub(crate) const GREEK: &[&str] = &[
    "alpha",
    "beta",
    "gamma",
    "delta",
    "epsilon",
    "varepsilon",
    "zeta",
    "eta",
    "theta",
    "vartheta",
    "iota",
    "kappa",
    "lambda",
    "mu",
    "nu",
    "xi",
    "pi",
    "rho",
    "sigma",
    "tau",
    "upsilon",
    "phi",
    "varphi",
    "chi",
    "psi",
    "omega",
    "Gamma",
    "Delta",
    "Theta",
    "Lambda",
    "Xi",
    "Pi",
    "Sigma",
    "Upsilon",
    "Phi",
    "Psi",
    "Omega",
    "infty",
    // ∂ in partial derivatives, and ∇ for a gradient.
    "partial",
    "nabla",
];

/// Greek letters typed or pasted as characters, and the names their
/// commands have. The two forms of ε, θ and φ are one letter here, since
/// they look alike on screen.
/// The Greek letter a name such as "theta" stands for.
pub fn greek_char(name: &str) -> Option<char> {
    GREEK_CHARS
        .iter()
        .find(|(_, n)| *n == name)
        .map(|(g, _)| *g)
}

const GREEK_CHARS: &[(char, &str)] = &[
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ε', "epsilon"),
    ('ϵ', "epsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ϑ', "theta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('π', "pi"),
    ('ρ', "rho"),
    ('σ', "sigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('φ', "phi"),
    ('ϕ', "phi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
    ('Γ', "Gamma"),
    ('Δ', "Delta"),
    ('Θ', "Theta"),
    ('Λ', "Lambda"),
    ('Ξ', "Xi"),
    ('Π', "Pi"),
    ('Σ', "Sigma"),
    ('Υ', "Upsilon"),
    ('Φ', "Phi"),
    ('Ψ', "Psi"),
    ('Ω', "Omega"),
    ('∞', "infty"),
    ('∂', "partial"),
    ('∇', "nabla"),
];

/// The name of a Greek letter typed as a character, such as `ω` for omega.
pub fn greek_name(c: char) -> Option<&'static str> {
    GREEK_CHARS.iter().find(|(g, _)| *g == c).map(|(_, n)| *n)
}

thread_local! {
    static VECTOR_OPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GRAPH_TIMES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Reads `\times` as Desmos's ×: the cross product of two 3D points,
/// and plain multiplication of anything else. Graph rows are read so.
pub fn with_graph_times<T>(f: impl FnOnce() -> T) -> T {
    let before = GRAPH_TIMES.with(|v| v.replace(true));
    let out = f();
    GRAPH_TIMES.with(|v| v.set(before));
    out
}

pub(crate) fn graph_times() -> bool {
    GRAPH_TIMES.with(|v| v.get())
}

/// Whether `\times`, `\cdot` and ⟨⟩ are read as vector operations.
pub fn vector_ops() -> bool {
    VECTOR_OPS.with(|v| v.get())
}

/// Reads with `\times` as the cross product, `\cdot` as the dot product
/// and ⟨a, b⟩ as a vector, as vector Solve does.
pub fn with_vector_ops<T>(f: impl FnOnce() -> T) -> T {
    let before = VECTOR_OPS.with(|v| v.replace(true));
    let out = f();
    VECTOR_OPS.with(|v| v.set(before));
    out
}

/// How many square brackets are open at the end of `toks`.
fn bracket_depth(toks: &[Tok]) -> i32 {
    toks.iter().fold(0, |d, t| match t {
        Tok::LBracket => d + 1,
        Tok::RBracket => d - 1,
        _ => d,
    })
}

pub fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = src.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            ' ' | '\t' | '\n' | '~' => i += 1,
            '0'..='9' | '.' => {
                if c == '.'
                    && chars
                        .get(i + 1)
                        .is_some_and(|n| n.is_ascii_alphabetic() || *n == '\\')
                {
                    toks.push(Tok::Dot);
                    i += 1;
                    continue;
                }
                if c == '.' && chars.get(i + 1) == Some(&'.') {
                    while chars.get(i) == Some(&'.') {
                        i += 1;
                    }
                    toks.push(Tok::Dots);
                    continue;
                }
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    // Stop before `..`, which is a range, not a decimal point.
                    if chars[i] == '.' && chars.get(i + 1) == Some(&'.') {
                        break;
                    }
                    i += 1;
                }
                let text: String = chars[start..i].iter().collect();
                let value = text
                    .parse::<f64>()
                    .map_err(|_| format!("'{text}' is not a number"))?;
                toks.push(Tok::Num(value));
            }
            'a'..='z' | 'A'..='Z' => {
                toks.push(Tok::Letter(c.to_string()));
                i += 1;
            }
            '\\' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                if start == i {
                    // A one-character command such as `\{`, `\ ` or `\,`.
                    let symbol = chars.get(i).copied().unwrap_or(' ');
                    i += 1;
                    match symbol {
                        '{' => toks.push(Tok::LCurly),
                        '}' => toks.push(Tok::RCurly),
                        '\\' => toks.push(Tok::RowBreak),
                        ' ' | ',' | ';' | ':' | '!' => {}
                        '%' => toks.push(Tok::Percent),
                        other => toks.push(Tok::Unsupported(other.to_string())),
                    }
                    continue;
                }
                let name: String = chars[start..i].iter().collect();
                i = command(&name, &chars, i, &mut toks)?;
            }
            '(' => push(&mut toks, Tok::LParen, &mut i),
            ')' => push(&mut toks, Tok::RParen, &mut i),
            '{' => push(&mut toks, Tok::LBrace, &mut i),
            '}' => push(&mut toks, Tok::RBrace, &mut i),
            '[' => push(&mut toks, Tok::LBracket, &mut i),
            ']' => push(&mut toks, Tok::RBracket, &mut i),
            '|' => push(&mut toks, Tok::Pipe, &mut i),
            '+' => push(&mut toks, Tok::Plus, &mut i),
            '-' => push(&mut toks, Tok::Minus, &mut i),
            '*' => push(&mut toks, Tok::Mul, &mut i),
            '/' => push(&mut toks, Tok::Div, &mut i),
            '^' => push(&mut toks, Tok::Caret, &mut i),
            '_' => push(&mut toks, Tok::Underscore, &mut i),
            ',' => push(&mut toks, Tok::Comma, &mut i),
            // `A[2;3]`: Desmos picks a matrix entry with a semicolon.
            ';' if bracket_depth(&toks) > 0 => push(&mut toks, Tok::Comma, &mut i),
            ':' => push(&mut toks, Tok::Colon, &mut i),
            '!' => push(&mut toks, Tok::Bang, &mut i),
            '\'' => push(&mut toks, Tok::Prime, &mut i),
            '=' => push(&mut toks, Tok::Eq, &mut i),
            '&' => push(&mut toks, Tok::Amp, &mut i),
            '<' => push(&mut toks, Tok::Lt, &mut i),
            '>' => push(&mut toks, Tok::Gt, &mut i),
            other => match greek_name(other) {
                Some(name) => push(&mut toks, Tok::Letter(name.to_owned()), &mut i),
                None => match symbol_char(other) {
                    Some(tok) => push(&mut toks, tok, &mut i),
                    None => return Err(format!("unexpected character '{other}'")),
                },
            },
        }
    }
    Ok(epsilon_delta(degrees(toks)))
}

/// x^{\\circ} (the degree sign) is x·π/180, as in Desmos: sin(30°) = 1/2.
fn degrees(toks: Vec<Tok>) -> Vec<Tok> {
    let circ = |t: Option<&Tok>| matches!(t, Some(Tok::Unsupported(n)) if n == "circ");
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        let used = match (toks.get(i), toks.get(i + 1)) {
            (Some(Tok::Caret), Some(Tok::LBrace))
                if circ(toks.get(i + 2)) && toks.get(i + 3) == Some(&Tok::RBrace) =>
            {
                4
            }
            (Some(Tok::Caret), _) if circ(toks.get(i + 1)) => 2,
            _ => 0,
        };
        if used > 0 {
            out.extend([
                Tok::Mul,
                Tok::LParen,
                Tok::Letter("pi".into()),
                Tok::Div,
                Tok::Num(180.0),
                Tok::RParen,
            ]);
            i += used;
            continue;
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// Typing epsilondelta in MathQuill gives ε then δ (each Greek name is
/// its own command), so ε δ called like a function is the ε-δ tool.
fn epsilon_delta(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        if let (Tok::Letter(e), Some(Tok::Letter(d)), Some(Tok::LParen)) =
            (&toks[i], toks.get(i + 1), toks.get(i + 2))
        {
            if (e == "epsilon" || e == "varepsilon") && d == "delta" {
                out.push(Tok::OpName("epsilondelta".into()));
                i += 2;
                continue;
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out
}

/// Re, Im and Arg are other names for real, imag and arg.
fn complex_alias(name: &str) -> &str {
    match name {
        "Re" => "real",
        "Im" => "imag",
        "Arg" => "arg",
        // The principal logarithm.
        "Log" => "ln",
        other => other,
    }
}

/// What is inside `{…}` (braces inside it kept) or the single character
/// or command after `\overline`, and the index after it.
fn braced(chars: &[char], mut i: usize) -> Result<(String, usize), String> {
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    match chars.get(i) {
        Some('{') => {
            let mut depth = 0;
            for j in i..chars.len() {
                match chars[j] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok((chars[i + 1..j].iter().collect(), j + 1));
                        }
                    }
                    _ => {}
                }
            }
            Err("Unfinished braces after \\overline".into())
        }
        Some('\\') => {
            let mut j = i + 1;
            while chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                j += 1;
            }
            Ok((chars[i..j].iter().collect(), j))
        }
        Some(c) => Ok((c.to_string(), i + 1)),
        None => Err("\\overline needs something under it".into()),
    }
}

/// The text in `{…}` after `\text`, with MathQuill's escapes undone, and
/// the index after the closing brace.
fn text_block(chars: &[char], mut i: usize) -> Result<(String, usize), String> {
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    if chars.get(i) != Some(&'{') {
        return Err("Text needs braces".into());
    }
    i += 1;
    let mut text = String::new();
    loop {
        match chars.get(i) {
            None => return Err("Unfinished text".into()),
            Some('}') => return Ok((text, i + 1)),
            Some('\\') => {
                i += 1;
                let start = i;
                while chars.get(i).is_some_and(|c| c.is_ascii_alphabetic()) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                match word.as_str() {
                    "" => {
                        // `\_`, `\{`, `\^` and the like stand for the character.
                        if let Some(c) = chars.get(i) {
                            text.push(*c);
                            i += 1;
                        }
                    }
                    "textasciicircum" => text.push('^'),
                    "backslash" => text.push('\\'),
                    "cdot" => text.push('·'),
                    other => text.push_str(other),
                }
                // `\^{}` and `\textasciicircum{}` end with empty braces.
                if chars.get(i) == Some(&'{') && chars.get(i + 1) == Some(&'}') {
                    i += 2;
                } else if chars.get(i) == Some(&' ') && !word.is_empty() {
                    i += 1;
                }
            }
            Some(c) => {
                text.push(*c);
                i += 1;
            }
        }
    }
}

fn push(toks: &mut Vec<Tok>, tok: Tok, i: &mut usize) {
    toks.push(tok);
    *i += 1;
}

/// Whether `word` is spelled at `at`, and not followed by another letter.
fn word_at(chars: &[char], at: usize, word: &str) -> bool {
    let n = word.chars().count();
    chars.len() >= at + n
        && chars[at..at + n].iter().copied().eq(word.chars())
        && !chars.get(at + n).is_some_and(|c| c.is_ascii_alphabetic())
}

/// The combining circumflex that marks a name typed with a hat over it:
/// `\hat{k}` is the name "k\u{302}", and `\hat{\theta}` "theta\u{302}".
pub const HAT: char = '\u{302}';
/// x̄, a name of its own (for letters that aren't complex), written x with
/// U+0304 after it.
pub const BAR: char = '\u{304}';
/// v⃗, written v with U+20D7 after it.
pub const VEC: char = '\u{20D7}';

/// Whether a name's letter carries a hat, bar or arrow.
pub fn accented(name: &str) -> bool {
    name.ends_with([HAT, BAR, VEC])
}

/// Letters whose bar means the complex conjugate, not a new name.
pub const COMPLEX_LETTERS: [&str; 2] = ["z", "w"];

/// The letter under an accent such as `\hat`: `{k}`, `k`, `{\theta}` or
/// `\theta`, and the index after it.
fn accented_letter(chars: &[char], mut i: usize) -> Result<(String, usize), String> {
    const ONE_LETTER: &str = "A hat, bar or arrow goes over one letter, like \\hat{k}";
    while chars.get(i) == Some(&' ') {
        i += 1;
    }
    let (inner, end): (String, usize) = match chars.get(i) {
        Some('{') => {
            let mut depth = 0;
            let mut j = i;
            loop {
                match chars.get(j) {
                    None => return Err(ONE_LETTER.into()),
                    Some('{') => depth += 1,
                    Some('}') => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            (chars[i + 1..j].iter().collect(), j + 1)
        }
        Some('\\') => {
            let mut j = i + 1;
            while chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                j += 1;
            }
            (chars[i..j].iter().collect(), j)
        }
        Some(c) => (c.to_string(), i + 1),
        None => return Err(ONE_LETTER.into()),
    };
    match tokenize(&inner)?.as_slice() {
        [Tok::Letter(l)]
            if !accented(l) && !matches!(l.as_str(), "partial" | "nabla" | "infty") =>
        {
            Ok((l.clone(), end))
        }
        _ => Err(ONE_LETTER.into()),
    }
}

/// Handles `\name`, returning the index after everything it consumed.
fn command(name: &str, chars: &[char], mut i: usize, toks: &mut Vec<Tok>) -> Result<usize, String> {
    let tok = match name {
        "left" | "right" => {
            let is_left = name == "left";
            // Skip spaces, then read the delimiter that follows.
            while chars.get(i) == Some(&' ') {
                i += 1;
            }
            let delim = chars.get(i).copied().ok_or("unfinished bracket")?;
            i += 1;
            match (delim, is_left) {
                ('(', _) => Tok::LParen,
                (')', _) => Tok::RParen,
                ('[', _) => Tok::LBracket,
                (']', _) => Tok::RBracket,
                ('|', true) => Tok::AbsOpen,
                ('|', false) => Tok::AbsClose,
                ('.', _) => return Ok(i),
                ('\\', _) => {
                    let next = chars.get(i).copied();
                    i += 1;
                    match (next, is_left) {
                        (Some('{'), _) => Tok::LCurly,
                        (Some('}'), _) => Tok::RCurly,
                        // ⌊x⌋ and ⌈x⌉ read as floor(x) and ceil(x).
                        _ if word_at(chars, i - 1, "lfloor") || word_at(chars, i - 1, "lceil") => {
                            let name = if chars[i - 1 + 1] == 'f' {
                                "floor"
                            } else {
                                "ceil"
                            };
                            i += name.len();
                            toks.push(Tok::OpName(name.into()));
                            Tok::LParen
                        }
                        // ⟨a, b⟩ while Solve reads vectors.
                        _ if word_at(chars, i - 1, "langle") => {
                            i += 5;
                            if vector_ops() {
                                Tok::LParen
                            } else {
                                Tok::Unsupported("langle".into())
                            }
                        }
                        _ if vector_ops() && word_at(chars, i - 1, "rangle") => {
                            i += 5;
                            Tok::RParen
                        }
                        _ if word_at(chars, i - 1, "rfloor") || word_at(chars, i - 1, "rceil") => {
                            i += if chars[i] == 'f' { 5 } else { 4 };
                            Tok::RParen
                        }
                        _ => {
                            // `\left\langle` and friends: read the word and give up.
                            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                                i += 1;
                            }
                            Tok::Unsupported("bracket".into())
                        }
                    }
                }
                _ => Tok::Unsupported("bracket".into()),
            }
        }
        "operatorname" => {
            // \operatorname{name}
            let mut j = i;
            while chars.get(j) == Some(&' ') {
                j += 1;
            }
            if chars.get(j) != Some(&'{') {
                return Err("\\operatorname needs a name".into());
            }
            j += 1;
            let start = j;
            while j < chars.len() && chars[j] != '}' {
                j += 1;
            }
            let op: String = chars[start..j].iter().collect();
            i = j + 1;
            // Desmos joins restrictions with the words and / or:
            // {0 ≤ x ≤ 2π and y ≥ 0}.
            // sn, cn and dn are only the Jacobi functions when called, so
            // dn/dt still reads as d·n over d·t.
            let called = {
                let mut k = i;
                while chars.get(k) == Some(&' ') {
                    k += 1;
                }
                chars.get(k) == Some(&'(')
                    || chars[k.min(chars.len())..].starts_with(&['\\', 'l', 'e', 'f', 't', '('])
            };
            match op.trim() {
                "and" => Tok::And,
                "or" => Tok::Or,
                o @ ("sn" | "cn" | "dn") if !called => {
                    toks.extend(o.chars().map(|c| Tok::Letter(c.to_string())));
                    return Ok(i);
                }
                _ => Tok::OpName(complex_alias(&op).to_owned()),
            }
        }
        "begin" | "end" => {
            // Only matrices: `\begin{bmatrix}` (or pmatrix, or plain matrix).
            let (env, end) = text_block(chars, i)?;
            if !matches!(env.as_str(), "bmatrix" | "pmatrix" | "matrix") {
                return Err(format!("'{env}' isn't supported"));
            }
            toks.push(if name == "begin" {
                Tok::MatrixOpen
            } else {
                Tok::MatrixClose
            });
            return Ok(end);
        }
        "frac" | "dfrac" | "tfrac" => Tok::Frac,
        "binom" | "dbinom" | "tbinom" => Tok::Binom,
        "sqrt" => Tok::Sqrt,
        // ℜ and ℑ, as MathQuill writes them: real and imaginary parts.
        "Re" | "Im" => Tok::OpName(complex_alias(name).to_owned()),
        "overline" | "bar" => {
            // x̄ over one letter that isn't complex: a name of its own.
            if let Ok((letter, end)) = accented_letter(chars, i) {
                if !crate::symbolic::cplx::is_complex(&letter) {
                    toks.push(Tok::Letter(format!("{letter}{BAR}")));
                    return Ok(end);
                }
            }
            // z̄: the conjugate, conj(z).
            let (inner, end) = braced(chars, i)?;
            toks.push(Tok::OpName("conj".into()));
            toks.push(Tok::LParen);
            toks.extend(tokenize(&inner)?);
            toks.push(Tok::RParen);
            return Ok(end);
        }
        "times" if vector_ops() || graph_times() => Tok::Cross,
        "cdot" if vector_ops() => Tok::VDot,
        "langle" if vector_ops() => Tok::LParen,
        "rangle" if vector_ops() => Tok::RParen,
        "cdot" | "times" | "ast" => Tok::Mul,
        "div" => Tok::Div,
        "le" | "leq" => Tok::Le,
        "ge" | "geq" => Tok::Ge,
        "lt" => Tok::Lt,
        "gt" => Tok::Gt,
        "ldots" | "dots" | "cdots" => Tok::Dots,
        "prime" => Tok::Prime,
        "sum" => Tok::Sum,
        "prod" => Tok::Prod,
        "int" => Tok::Int,
        "lim" => Tok::Lim,
        "lfloor" | "lceil" => {
            toks.push(Tok::OpName(
                if name == "lfloor" { "floor" } else { "ceil" }.into(),
            ));
            Tok::LParen
        }
        "rfloor" | "rceil" => Tok::RParen,
        "to" | "rightarrow" => Tok::Arrow,
        "sim" => Tok::Tilde,
        "mathrm" | "text" | "textrm" | "textnormal" => {
            let (text, end) = text_block(chars, i)?;
            let text = text.trim();
            let lower = text.to_lowercase();
            if text.is_empty() {
                return Ok(end);
            }
            let tok = match ["in ", "to ", "→"].iter().find(|w| lower.starts_with(*w)) {
                Some(w) => Tok::UnitTarget(text[w.len()..].trim().to_owned()),
                None => Tok::Unit(text.to_owned()),
            };
            toks.push(tok);
            return Ok(end);
        }
        "vec" | "overrightarrow" => {
            // `\vec{v}`: v⃗, a name of its own.
            let (letter, end) = accented_letter(chars, i)?;
            toks.push(Tok::Letter(format!("{letter}{VEC}")));
            return Ok(end);
        }
        "hat" | "widehat" => {
            // `\hat{k}`: k̂, a name of its own, written k with U+0302 after it.
            let (letter, end) = accented_letter(chars, i)?;
            toks.push(Tok::Letter(format!("{letter}{HAT}")));
            return Ok(end);
        }
        "mathit" => {
            return Err(format!("text (\\{name}) is not supported"));
        }
        "mathcal" => {
            // 𝓕{f}, 𝓛{f}, 𝒵{f}, ℳ{f}, ℋ{f}: transforms, worked out by Solve.
            let (text, _) = text_block(chars, i)?;
            let what = match text.trim() {
                "F" => "A Fourier transform",
                "L" => "A Laplace transform",
                "Z" => "A Z-transform",
                "M" => "A Mellin transform",
                "H" => "A Hilbert (or, with a subscript, Hankel) transform",
                _ => return Err("\\mathcal letters are for transforms: F, L, Z, M or H".into()),
            };
            return Err(format!("{what}: press Solve to work it out"));
        }
        "mathbb" | "Bbb" => {
            let (text, end) = text_block(chars, i)?;
            let mut letters = text.trim().chars();
            match (letters.next(), letters.next()) {
                (Some(l), None) if l.is_ascii_alphanumeric() => toks.push(Tok::NumSet(l)),
                _ => return Err("\\mathbb takes one letter, like \\mathbb{R}".into()),
            }
            return Ok(end);
        }
        "in" | "isin" => Tok::In,
        "notin" => Tok::NotIn,
        "ni" => {
            // `A \ni x` is `x \in A`: rare enough to leave to documents.
            Tok::Unsupported(name.to_string())
        }
        "cup" => Tok::Cup,
        "cap" => Tok::Cap,
        "setminus" | "smallsetminus" => Tok::SetMinus,
        "varnothing" | "emptyset" => Tok::EmptySet,
        "forall" => Tok::ForAll,
        "exists" => {
            let mut j = i;
            while chars.get(j) == Some(&' ') {
                j += 1;
            }
            if chars.get(j) == Some(&'!') {
                i = j + 1;
                Tok::ExistsOne
            } else {
                Tok::Exists
            }
        }
        "nexists" => Tok::NExists,
        "neg" | "lnot" => Tok::Not,
        "wedge" | "land" => Tok::And,
        "vee" | "lor" => Tok::Or,
        "oplus" | "veebar" => Tok::Xor,
        "Rightarrow" | "implies" | "Longrightarrow" => Tok::Implies,
        "Leftarrow" | "impliedby" | "Longleftarrow" => Tok::ImpliedBy,
        "Leftrightarrow" | "iff" | "Longleftrightarrow" => Tok::Iff,
        "mid" => Tok::Divides,
        "nmid" => Tok::NotDivides,
        "subset" | "subseteq" | "subsetneq" | "supset" | "supseteq" | "supsetneq" | "nsubset"
        | "nsubseteq" | "nsupset" | "nsupseteq" => {
            let negated = name.starts_with('n');
            let base = name.trim_start_matches('n');
            Tok::Subset(SubsetRel {
                superset: base.starts_with("sup"),
                or_equal: base.ends_with("eq") && !base.ends_with("neq"),
                proper: base.ends_with("neq"),
                negated,
            })
        }
        n if GREEK.contains(&n) => Tok::Letter(n.to_string()),
        n if crate::builtins::is_operator_name(n)
            || n == "sphere"
            || crate::ast::ShapeFn::from_name(n).is_some()
            || crate::ast::Method::from_name(n).is_some()
            || crate::matrix::is_function(n) =>
        {
            Tok::OpName(n.to_string())
        }
        other => Tok::Unsupported(other.to_string()),
    };
    toks.push(tok);
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tok::*;

    #[test]
    fn tokenizes_mathquill_output() {
        let toks = tokenize("y=\\sin\\left(x\\right)+\\frac{3}{4}").unwrap();
        assert_eq!(
            toks,
            vec![
                Letter("y".into()),
                Eq,
                OpName("sin".into()),
                LParen,
                Letter("x".into()),
                RParen,
                Plus,
                Frac,
                LBrace,
                Num(3.0),
                RBrace,
                LBrace,
                Num(4.0),
                RBrace
            ]
        );
    }

    #[test]
    fn floor_and_ceiling_brackets() {
        let toks =
            tokenize("2\\left\\lfloor x\\right\\rfloor +\\left\\lceil y\\right\\rceil ").unwrap();
        assert_eq!(
            toks,
            vec![
                Num(2.0),
                OpName("floor".into()),
                LParen,
                Letter("x".into()),
                RParen,
                Plus,
                OpName("ceil".into()),
                LParen,
                Letter("y".into()),
                RParen
            ]
        );
        assert_eq!(
            tokenize("\\lfloor x\\rfloor").unwrap(),
            tokenize("\\left\\lfloor x\\right\\rfloor ").unwrap()
        );
    }

    #[test]
    fn operatorname_greek_and_abs() {
        let toks = tokenize("\\operatorname{floor}\\left|\\theta \\right|\\le 2.5").unwrap();
        assert_eq!(
            toks,
            vec![
                OpName("floor".into()),
                AbsOpen,
                Letter("theta".into()),
                AbsClose,
                Le,
                Num(2.5)
            ]
        );
    }

    #[test]
    fn hat_letters() {
        let hat = |l: &str| Letter(format!("{l}{HAT}"));
        assert_eq!(
            tokenize("2\\hat{k}+\\hat j\\cdot \\hat{\\theta }_{1}").unwrap(),
            vec![
                Num(2.0),
                hat("k"),
                Plus,
                hat("j"),
                Mul,
                hat("theta"),
                Underscore,
                LBrace,
                Num(1.0),
                RBrace
            ]
        );
        assert_eq!(tokenize("\\hat\\omega").unwrap(), vec![hat("omega")]);
        assert!(tokenize("\\hat{xy}").is_err());
        assert_eq!(
            tokenize("\\bar{x}+\\overline{z}+\\vec{v}").unwrap(),
            vec![
                Letter(format!("x{BAR}")),
                Plus,
                OpName("conj".into()),
                LParen,
                Letter("z".into()),
                RParen,
                Plus,
                Letter(format!("v{VEC}"))
            ]
        );
        assert!(tokenize("\\hat{}").is_err());
    }
}
