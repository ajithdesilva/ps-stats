// Oprs -- process monitor for Linux
// Copyright (C) 2020-2025  Laurent Pelecq
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use log::warn;
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::{tag, take_while},
    character::complete::char,
    combinator::{all_consuming, opt},
    multi::many0,
    sequence::preceded,
};
use std::result;
use std::str::FromStr;
use strum::IntoEnumIterator;

use super::{Aggregation, AggregationSet, MetricId};

/// Expands limited globbing
/// Allowed: prefix mem:*, suffix *:call, middle io:*:call
fn expand_metric_name(metric_ids: &mut Vec<MetricId>, name: &str) {
    if let Some(suffix) = name.strip_prefix("*:") {
        // match by suffix
        MetricId::iter()
            .filter(|id| id.as_str().ends_with(suffix))
            .for_each(|id| metric_ids.push(id));
    } else if let Some(prefix) = name.strip_suffix(":*") {
        // match by prefix
        MetricId::iter()
            .filter(|id| id.as_str().starts_with(prefix))
            .for_each(|id| metric_ids.push(id));
    } else {
        let parts: Vec<&str> = name.split(":*:").collect();
        if parts.len() != 2 {
            return;
        }
        let prefix = parts[0];
        let suffix = parts[1];
        MetricId::iter()
            .filter(|id| {
                let name = id.as_str();
                name.starts_with(prefix) && name.ends_with(suffix)
            })
            .for_each(|id| metric_ids.push(id));
    }
}

/// parse a metric name or pattern
fn parse_metric_pattern(input: &str) -> IResult<&str, &str> {
    take_while(|c: char| c == ':' || c == '*' || c.is_ascii_lowercase())(input)
}

/// Parse metric name such as abc:def
fn parse_metric(input: &str) -> IResult<&str, Vec<MetricId>> {
    let (input, name) = parse_metric_pattern(input)?;
    let mut metric_ids = Vec::new();
    match MetricId::from_str(name) {
        Ok(id) => metric_ids.push(id),
        Err(_) => expand_metric_name(&mut metric_ids, name),
    }
    Ok((input, metric_ids))
}

/// Parse aggregations: optional -raw followed by optional +min, ...
fn parse_aggregations(input: &str) -> IResult<&str, AggregationSet> {
    let mut agg = AggregationSet::new();
    let (input, res) = opt(preceded(char('-'), tag("raw"))).parse(input)?;
    if res.is_none() {
        agg.set(Aggregation::None);
    }
    let (input, variants) = many0(preceded(
        char('+'),
        alt((tag("min"), tag("max"), tag("ratio"))),
    ))
    .parse(input)?;
    for name in variants {
        agg.set(Aggregation::from_str(name).unwrap());
    }
    Ok((input, agg))
}

/// Parse metric specification with possibly garbage at the end
fn parse_metric_spec_partial(input: &str) -> IResult<&str, (Vec<MetricId>, AggregationSet)> {
    let (input, metric_ids) = parse_metric(input)?;
    let (input, aggs) = parse_aggregations(input)?;
    Ok((input, (metric_ids, aggs)))
}

/// Parse metric specification name[-raw][+modifier]*
pub fn parse_metric_spec(input: &str) -> result::Result<(Vec<MetricId>, AggregationSet), ()> {
    match all_consuming(parse_metric_spec_partial).parse(input) {
        Ok((_, res)) => Ok(res),
        Err(err) => {
            warn!("{input}: parsing failed: {err:?}");
            Err(())
        }
    }
}
