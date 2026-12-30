//! The structure of a formula, from what binds least tightly to what binds most:
//!
//! ```text
//! disjunction = conjunction { "or" conjunction }
//! conjunction = operand { ["and"] operand }
//! operand     = "not" operand | ["under:"] "(" disjunction ")" | word
//! ```

use winnow::{
    LocatingSlice, ModalParser, ModalResult, Parser, Stateful,
    ascii::{Caseless, multispace0},
    combinator::{alt, cut_err, delimited, eof, fail, not, preceded, repeat, terminated},
    error::{ContextError, StrContext, StrContextValue},
    stream::Location,
    token::{take_till, take_while},
};

use super::{Expr, MAX_NESTING};

/// One word of the text, not interpreted yet: `under:movies`.
pub struct Word {
    /// In bytes.
    pub position: usize,
    /// Without the quotes.
    pub text: String,
}

/// With the current nesting.
type Input<'a> = Stateful<LocatingSlice<&'a str>, usize>;

/// The error is its position in bytes, and a message.
pub fn parse(text: &str) -> Result<Expr<Word>, (usize, String)> {
    delimited(
        multispace0,
        disjunction,
        eof.context(expected("a condition")),
    )
    .parse(Input {
        input: LocatingSlice::new(text),
        state: 0,
    })
    .map_err(|e| {
        let message = e.inner().to_string();
        // It has a second line if several things were expected.
        (e.offset(), message.replace('\n', ", "))
    })
}

fn expected(what: &'static str) -> StrContext {
    StrContext::Expected(StrContextValue::Description(what))
}

fn disjunction(input: &mut Input) -> ModalResult<Expr<Word>> {
    let first = conjunction.parse_next(input)?;
    let rest: Vec<_> =
        repeat(0.., preceded(keyword("or"), cut_err(conjunction))).parse_next(input)?;
    Ok(rest.into_iter().fold(first, Expr::or))
}

fn conjunction(input: &mut Input) -> ModalResult<Expr<Word>> {
    let first = operand.parse_next(input)?;
    let next = alt((preceded(keyword("and"), cut_err(operand)), operand));
    let rest: Vec<_> = repeat(0.., next).parse_next(input)?;
    Ok(rest.into_iter().fold(first, Expr::and))
}

fn operand(input: &mut Input) -> ModalResult<Expr<Word>> {
    input.state += 1;
    let result = if input.state > MAX_NESTING {
        cut_err(fail.context(expected("less nesting"))).parse_next(input)
    } else {
        operand_inside(input)
    };
    input.state -= 1;
    result
}

fn operand_inside(input: &mut Input) -> ModalResult<Expr<Word>> {
    alt((
        preceded(keyword("not"), cut_err(operand)).map(Expr::negate),
        preceded(Caseless("under:"), in_parentheses).map(Expr::under),
        in_parentheses,
        word.map(Expr::Is),
        // Not added to the errors above, which are more precise.
        fail.context(expected("a condition")),
    ))
    .parse_next(input)
}

fn in_parentheses(input: &mut Input) -> ModalResult<Expr<Word>> {
    delimited(
        symbol('('),
        cut_err(disjunction),
        cut_err(symbol(')')).context(expected("a closing parenthesis")),
    )
    .parse_next(input)
}

// The parsers below also skip the spaces that follow.

fn symbol<'a>(c: char) -> impl ModalParser<Input<'a>, char, ContextError> {
    terminated(c, multispace0)
}

fn keyword<'a>(keyword: &'static str) -> impl ModalParser<Input<'a>, &'a str, ContextError> {
    terminated(bare, multispace0).verify(|s: &str| s.eq_ignore_ascii_case(keyword))
}

/// Quotes can be anywhere in a word: `url:"x.org/a_(b)"`.
fn word(input: &mut Input) -> ModalResult<Word> {
    not(alt((keyword("and"), keyword("or"), keyword("not")))).parse_next(input)?;
    let position = input.current_token_start();
    let quoted = delimited(
        '"',
        take_till(0.., '"'),
        cut_err('"').context(expected("a closing quote")),
    );
    let parts: Vec<&str> = repeat(1.., alt((quoted, bare))).parse_next(input)?;
    if parts.last().is_some_and(|part| part.ends_with(':')) {
        let message = "a value: only under: can have parentheses";
        cut_err(not('('))
            .context(expected(message))
            .parse_next(input)?;
    }
    multispace0.parse_next(input)?;
    Ok(Word {
        position,
        text: parts.concat(),
    })
}

fn bare<'a>(input: &mut Input<'a>) -> ModalResult<&'a str> {
    take_while(1.., |c: char| !c.is_whitespace() && !"()\"".contains(c)).parse_next(input)
}
