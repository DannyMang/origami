use crate::nested;
use boa_engine::{
    ast::{
        Expression, Position, Span, Spanned, Statement, StatementListItem,
        declaration::{Binding, Variable},
        expression::{
            Call, New,
            access::{PropertyAccess, PropertyAccessField},
            literal::PropertyDefinition,
        },
        function::FunctionBody,
        scope::Scope,
        visitor::{VisitWith, Visitor},
    },
    interner::{Interner, Sym},
    parser::{Parser, Source},
};
use std::{ops::ControlFlow, thread};

#[derive(Default)]
struct Sites {
    name: Option<Sym>,
    homes: Vec<Span>,
    open: Vec<Span>,
    reads: Vec<(Position, Option<Span>)>,
    wraps: Vec<(Position, bool, Position, bool, u32, &'static str)>,
}

fn head(e: &Expression) -> Option<(Position, bool)> {
    match e {
        Expression::Call(call) => head(call.function()),
        Expression::New(new) => head(new.call().function()).map(|h| (h.0, true)),
        Expression::PropertyAccess(PropertyAccess::Simple(access)) => head(access.target()),
        Expression::Identifier(_)
        | Expression::Parenthesized(_)
        | Expression::Literal(_)
        | Expression::ArrayLiteral(_)
        | Expression::ObjectLiteral(_)
        | Expression::TemplateLiteral(_) => Some((e.span().start(), false)),
        _ => None,
    }
}

impl Sites {
    fn wrap(&mut self, e: &Expression, line: Option<u32>, call: &'static str) {
        let keyed = |a: &PropertyAccess| matches!(a, PropertyAccess::Simple(a) if matches!(a.field(), PropertyAccessField::Expr(_)));
        let keyed = matches!(e, Expression::PropertyAccess(a) if keyed(a));
        if let Some((from, made)) = head(e) {
            self.wraps
                .push((from, made, e.span().end(), keyed, line.unwrap_or(from.line_number()), call));
        }
    }
}

impl<'a> Visitor<'a> for Sites {
    type BreakTy = ();

    fn visit_expression(&mut self, e: &'a Expression) -> ControlFlow<()> {
        if let Expression::Identifier(id) = e
            && Some(id.sym()) == self.name
        {
            self.reads.push((id.span().start(), self.open.last().copied()));
        }
        e.visit_with(self)
    }

    fn visit_property_definition(&mut self, p: &'a PropertyDefinition) -> ControlFlow<()> {
        if let PropertyDefinition::IdentifierReference(id) = p
            && Some(id.sym()) == self.name
        {
            self.reads.push((id.span().start(), self.open.last().copied()));
        }
        p.visit_with(self)
    }

    fn visit_function_body(&mut self, body: &'a FunctionBody) -> ControlFlow<()> {
        self.homes.push(body.span());
        self.open.push(body.span());
        let _ = body.visit_with(self);
        self.open.pop();
        ControlFlow::Continue(())
    }

    fn visit_call(&mut self, call: &'a Call) -> ControlFlow<()> {
        if let Expression::PropertyAccess(PropertyAccess::Simple(access)) = call.function().flatten() {
            self.wrap(access.target(), Some(access.field().span().start().line_number()), "__n");
        }
        call.visit_with(self)
    }

    fn visit_new(&mut self, new: &'a New) -> ControlFlow<()> {
        new.call().visit_with(self)
    }

    fn visit_variable(&mut self, v: &'a Variable) -> ControlFlow<()> {
        if let (Binding::Pattern(_), Some(init)) = (v.binding(), v.init()) {
            self.wrap(init, None, "__d");
        }
        v.visit_with(self)
    }
}

fn walk(src: &str, name: Option<&str>) -> Option<Sites> {
    let mut names = Interner::default();
    let script = Parser::new(Source::from_bytes(src))
        .parse_script(&Scope::new_global(), &mut names)
        .ok()?;
    let mut sites = Sites {
        name: name.and_then(|n| names.get(n)),
        ..Default::default()
    };
    let _ = script.visit_with(&mut sites);
    Some(sites)
}

const LONGEST: usize = 1 << 16;

fn deep<T: Send>(long: usize, work: impl FnOnce() -> Option<T> + Send) -> Option<T> {
    thread::scope(|s| {
        let work = thread::Builder::new().stack_size((long << 15).max(256 << 20)).spawn_scoped(s, work);
        work.ok()?.join().ok()?
    })
}

pub fn reads(src: &str) -> bool {
    nested(src, false).is_ok() && deep(src.len(), || walk(src, None).map(drop)).is_some()
}

fn method(call: &str) -> Option<String> {
    let mut names = Interner::default();
    let src = format!("(v.{call})");
    let script = Parser::new(Source::from_bytes(&src))
        .parse_script(&Scope::new_global(), &mut names)
        .ok()?;
    let [StatementListItem::Statement(only)] = script.statements().statements() else {
        return None;
    };
    let Statement::Expression(Expression::Parenthesized(all)) = &**only else {
        return None;
    };
    let Expression::Call(call) = all.expression() else { return None };
    let Expression::PropertyAccess(PropertyAccess::Simple(access)) = call.function() else {
        return None;
    };
    match (access.target(), access.field()) {
        (Expression::Identifier(_), PropertyAccessField::Const(name)) => Some(names.resolve(name.sym())?.to_string()),
        _ => None,
    }
}

pub fn methods(calls: &[&str]) -> Option<Vec<String>> {
    let long = calls.iter().map(|c| c.len()).sum();
    if long > LONGEST || calls.iter().any(|c| nested(c, true).is_err()) {
        return None;
    }
    deep(long, || calls.iter().map(|c| method(c)).collect())
}

pub fn used(src: &str, name: &str, at: Option<Position>) -> u32 {
    let Some(sites) = walk(src, Some(name)) else { return 0 };
    let home = at.and_then(|p| sites.homes.iter().rfind(|h| h.start() <= p && p < h.end()));
    let near: Vec<Position> = sites.reads.iter().filter(|r| r.1.as_ref() == home).map(|r| r.0).collect();
    let on = at.and_then(|p| near.iter().find(|r| r.line_number() == p.line_number()));
    let next = near.iter().find(|r| at.is_none_or(|p| **r > p));
    let lone = sites.reads.first().filter(|_| sites.reads.len() == 1).map(|r| &r.0);
    on.or(next).or(lone).map_or(0, |p| p.line_number())
}

pub fn mark(src: &str) -> Option<String> {
    let wraps = walk(src, None)?.wraps;
    let rows: Vec<usize> = [0].into_iter().chain(src.match_indices('\n').map(|m| m.0 + 1)).collect();
    let byte = |p: Position| {
        let row = &src[*rows.get(p.line_number() as usize - 1)?..];
        let col = row.char_indices().nth(p.column_number() as usize - 1);
        Some(rows[p.line_number() as usize - 1] + col.map_or(row.len(), |c| c.0))
    };
    let mut edits = vec![];
    for (i, (from, made, to, keyed, line, call)) in wraps.iter().enumerate() {
        let (mut a, mut b) = (byte(*from)?, byte(*to)?);
        if *made {
            let Some(before) = src[..a].trim_end().strip_suffix("new") else {
                continue;
            };
            a = before.len();
        }
        if *keyed {
            let rest = src[b..].trim_start();
            if !rest.starts_with(']') {
                continue;
            }
            b = src.len() - rest.len() + 1;
        }
        edits.push((a, a as isize - b as isize, i, format!("{call}({line}, ")));
        edits.push((b, 0, i, ")".into()));
    }
    edits.sort();
    let (mut out, mut at) = (String::new(), 0);
    for (i, _, _, text) in &edits {
        out += &src[at..*i];
        out += text;
        at = *i;
    }
    (!edits.is_empty()).then(|| out + &src[at..])
}

#[cfg(test)]
mod tests {
    use super::{LONGEST, methods, reads};

    // code that nests as deep as the longest copied look can is read or refused without running out of stack
    #[test]
    fn deep_code_is_read_or_refused() {
        for (open, mid, shut, fits) in [
            ("a=>", "1", "", true),
            ("!", "1", "", true),
            ("x?", "1", ":1", true),
            ("[\"]\",", "1", "]", true),
            ("(", "1", ")", false),
            ("[", "1", "]", false),
        ] {
            let n = (LONGEST - 7) / (open.len() + shut.len());
            let call = |n: usize| format!("blur({}{mid}{})", open.repeat(n), shut.repeat(n));
            assert_eq!(methods(&[&call(n)]).is_some(), fits, "{open}");
            assert_eq!(methods(&[&call(n), &call(n)]), None, "{open}");
        }
        assert!(reads(&format!("{}1", "!".repeat(200_000))));
        assert!(!reads(&format!("{}1{}", "[".repeat(20_000), "]".repeat(20_000))));
    }
}
