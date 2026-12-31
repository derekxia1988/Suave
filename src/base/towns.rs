//! Where the larger towns are, roughly, so that no name has to be sent anywhere to find out. A tenth of a degree is some ten
//! kilometres, which is all the weather is asked about. One that is not here can be looked up (`places.rs`), or written as two numbers.

/// Name, degrees north and degrees east.
#[rustfmt::skip]
const TOWNS: &[(&str, f32, f32)] = &[
    // Africa.
    ("Abidjan", 5.4, -4.0), ("Abuja", 9.1, 7.4), ("Accra", 5.6, -0.2), ("Addis Ababa", 9.0, 38.7), ("Alexandria", 31.2, 29.9), ("Algiers", 36.8, 3.1),
    ("Cairo", 30.0, 31.2), ("Cape Town", -33.9, 18.4), ("Casablanca", 33.6, -7.6), ("Dakar", 14.7, -17.5), ("Dar es Salaam", -6.8, 39.3),
    ("Durban", -29.9, 31.0), ("Harare", -17.8, 31.1), ("Johannesburg", -26.2, 28.0), ("Kampala", 0.3, 32.6), ("Khartoum", 15.5, 32.6),
    ("Kigali", -1.9, 30.1), ("Kinshasa", -4.3, 15.3), ("Lagos", 6.5, 3.4), ("Luanda", -8.8, 13.2), ("Lusaka", -15.4, 28.3), ("Maputo", -25.9, 32.6),
    ("Nairobi", -1.3, 36.8), ("Pretoria", -25.7, 28.2), ("Rabat", 34.0, -6.8), ("Tripoli", 32.9, 13.2), ("Tunis", 36.8, 10.2),
    // The near east.
    ("Abu Dhabi", 24.5, 54.4), ("Amman", 32.0, 35.9), ("Ankara", 39.9, 32.9), ("Baghdad", 33.3, 44.4), ("Beirut", 33.9, 35.5), ("Damascus", 33.5, 36.3),
    ("Doha", 25.3, 51.5), ("Dubai", 25.2, 55.3), ("Istanbul", 41.0, 29.0), ("Izmir", 38.4, 27.1), ("Jeddah", 21.5, 39.2), ("Jerusalem", 31.8, 35.2),
    ("Kuwait City", 29.4, 48.0), ("Manama", 26.2, 50.6), ("Muscat", 23.6, 58.4), ("Riyadh", 24.7, 46.7), ("Tehran", 35.7, 51.4), ("Tel Aviv", 32.1, 34.8),
    // Europe.
    ("Aarhus", 56.2, 10.2), ("Amsterdam", 52.4, 4.9), ("Antwerp", 51.2, 4.4), ("Athens", 38.0, 23.7), ("Barcelona", 41.4, 2.2), ("Basel", 47.6, 7.6),
    ("Belfast", 54.6, -5.9), ("Belgrade", 44.8, 20.5), ("Bergen", 60.4, 5.3), ("Berlin", 52.5, 13.4), ("Bern", 46.9, 7.4), ("Bilbao", 43.3, -2.9),
    ("Birmingham", 52.5, -1.9), ("Bologna", 44.5, 11.3), ("Bordeaux", 44.8, -0.6), ("Bratislava", 48.1, 17.1), ("Bremen", 53.1, 8.8), ("Brno", 49.2, 16.6),
    ("Brussels", 50.8, 4.4), ("Bucharest", 44.4, 26.1), ("Budapest", 47.5, 19.0), ("Cardiff", 51.5, -3.2), ("Chisinau", 47.0, 28.9), ("Cluj", 46.8, 23.6),
    ("Cologne", 50.9, 7.0), ("Copenhagen", 55.7, 12.6), ("Cork", 51.9, -8.5), ("Dortmund", 51.5, 7.5), ("Dresden", 51.1, 13.7), ("Dublin", 53.3, -6.3),
    ("Dusseldorf", 51.2, 6.8), ("Edinburgh", 56.0, -3.2), ("Essen", 51.5, 7.0), ("Florence", 43.8, 11.3), ("Frankfurt", 50.1, 8.7), ("Gdansk", 54.4, 18.6),
    ("Geneva", 46.2, 6.1), ("Genoa", 44.4, 8.9), ("Glasgow", 55.9, -4.3), ("Gothenburg", 57.7, 12.0), ("Graz", 47.1, 15.4), ("Hamburg", 53.6, 10.0),
    ("Hanover", 52.4, 9.7), ("Helsinki", 60.2, 24.9), ("Innsbruck", 47.3, 11.4), ("Kharkiv", 50.0, 36.2), ("Krakow", 50.1, 19.9), ("Kyiv", 50.5, 30.5),
    ("Leeds", 53.8, -1.5), ("Leipzig", 51.3, 12.4), ("Lille", 50.6, 3.1), ("Lisbon", 38.7, -9.1), ("Liverpool", 53.4, -3.0), ("Ljubljana", 46.1, 14.5),
    ("London", 51.5, -0.1), ("Luxembourg", 49.6, 6.1), ("Lviv", 49.8, 24.0), ("Lyon", 45.8, 4.8), ("Madrid", 40.4, -3.7), ("Malaga", 36.7, -4.4),
    ("Malmo", 55.6, 13.0), ("Manchester", 53.5, -2.2), ("Marseille", 43.3, 5.4), ("Milan", 45.5, 9.2), ("Minsk", 53.9, 27.6), ("Moscow", 55.8, 37.6),
    ("Munich", 48.1, 11.6), ("Nantes", 47.2, -1.6), ("Naples", 40.9, 14.3), ("Nice", 43.7, 7.3), ("Nicosia", 35.2, 33.4), ("Nuremberg", 49.5, 11.1),
    ("Odesa", 46.5, 30.7), ("Oslo", 59.9, 10.8), ("Palermo", 38.1, 13.4), ("Paris", 48.9, 2.4), ("Porto", 41.1, -8.6), ("Poznan", 52.4, 16.9),
    ("Prague", 50.1, 14.4), ("Reykjavik", 64.1, -21.9), ("Riga", 56.9, 24.1), ("Rome", 41.9, 12.5), ("Rotterdam", 51.9, 4.5),
    ("Saint Petersburg", 59.9, 30.3), ("Salzburg", 47.8, 13.0), ("Sarajevo", 43.9, 18.4), ("Seville", 37.4, -6.0), ("Skopje", 42.0, 21.4),
    ("Sofia", 42.7, 23.3), ("Stockholm", 59.3, 18.1), ("Strasbourg", 48.6, 7.8), ("Stuttgart", 48.8, 9.2), ("Tallinn", 59.4, 24.8),
    ("Tampere", 61.5, 23.8), ("The Hague", 52.1, 4.3), ("Thessaloniki", 40.6, 22.9), ("Tirana", 41.3, 19.8), ("Toulouse", 43.6, 1.4),
    ("Turin", 45.1, 7.7), ("Utrecht", 52.1, 5.1), ("Valencia", 39.5, -0.4), ("Valletta", 35.9, 14.5), ("Venice", 45.4, 12.3), ("Vienna", 48.2, 16.4),
    ("Vilnius", 54.7, 25.3), ("Warsaw", 52.2, 21.0), ("Wroclaw", 51.1, 17.0), ("Zagreb", 45.8, 16.0), ("Zurich", 47.4, 8.5),
    // Asia.
    ("Ahmedabad", 23.0, 72.6), ("Almaty", 43.2, 76.9), ("Astana", 51.1, 71.4), ("Bacolod", 10.7, 122.9), ("Baguio", 16.4, 120.6), ("Baku", 40.4, 49.9),
    ("Bandung", -6.9, 107.6), ("Bangalore", 13.0, 77.6), ("Bangkok", 13.8, 100.5), ("Beijing", 39.9, 116.4), ("Busan", 35.2, 129.1),
    ("Cagayan de Oro", 8.5, 124.6), ("Cebu", 10.3, 123.9), ("Chengdu", 30.7, 104.1), ("Chennai", 13.1, 80.3), ("Chiang Mai", 18.8, 99.0),
    ("Chongqing", 29.6, 106.6), ("Colombo", 6.9, 79.9), ("Da Nang", 16.1, 108.2), ("Davao", 7.1, 125.6), ("Delhi", 28.7, 77.1), ("Denpasar", -8.7, 115.2),
    ("Dhaka", 23.8, 90.4), ("Fukuoka", 33.6, 130.4), ("Guangzhou", 23.1, 113.3), ("Hangzhou", 30.3, 120.2), ("Hanoi", 21.0, 105.8),
    ("Harbin", 45.8, 126.5), ("Hiroshima", 34.4, 132.5), ("Ho Chi Minh City", 10.8, 106.7), ("Hong Kong", 22.3, 114.2), ("Hyderabad", 17.4, 78.5),
    ("Iloilo", 10.7, 122.6), ("Incheon", 37.5, 126.7), ("Islamabad", 33.7, 73.0), ("Jaipur", 26.9, 75.8), ("Jakarta", -6.2, 106.8), ("Kabul", 34.5, 69.2),
    ("Kaohsiung", 22.6, 120.3), ("Karachi", 24.9, 67.0), ("Kathmandu", 27.7, 85.3), ("Kobe", 34.7, 135.2), ("Kolkata", 22.6, 88.4),
    ("Kuala Lumpur", 3.1, 101.7), ("Kyoto", 35.0, 135.8), ("Lahore", 31.5, 74.3), ("Macau", 22.2, 113.5), ("Makati", 14.6, 121.0),
    ("Manila", 14.6, 121.0), ("Mumbai", 19.1, 72.9), ("Nagoya", 35.2, 136.9), ("Naha", 26.2, 127.7), ("Nanjing", 32.1, 118.8), ("Osaka", 34.7, 135.5),
    ("Penang", 5.4, 100.3), ("Phnom Penh", 11.6, 104.9), ("Pune", 18.5, 73.9), ("Quezon City", 14.7, 121.0), ("Sapporo", 43.1, 141.4),
    ("Sendai", 38.3, 140.9), ("Seoul", 37.6, 127.0), ("Shanghai", 31.2, 121.5), ("Shenzhen", 22.5, 114.1), ("Singapore", 1.4, 103.8),
    ("Surabaya", -7.3, 112.7), ("Taichung", 24.1, 120.7), ("Taipei", 25.0, 121.6), ("Tashkent", 41.3, 69.2), ("Tbilisi", 41.7, 44.8),
    ("Tianjin", 39.1, 117.2), ("Tokyo", 35.7, 139.7), ("Ulaanbaatar", 47.9, 106.9), ("Urumqi", 43.8, 87.6), ("Vientiane", 18.0, 102.6),
    ("Wuhan", 30.6, 114.3), ("Xian", 34.3, 108.9), ("Yangon", 16.8, 96.2), ("Yerevan", 40.2, 44.5), ("Yokohama", 35.4, 139.6),
    ("Zamboanga", 6.9, 122.1),
    // Australia and the Pacific.
    ("Adelaide", -34.9, 138.6), ("Auckland", -36.8, 174.8), ("Brisbane", -27.5, 153.0), ("Canberra", -35.3, 149.1), ("Christchurch", -43.5, 172.6),
    ("Darwin", -12.5, 130.8), ("Hobart", -42.9, 147.3), ("Honolulu", 21.3, -157.9), ("Melbourne", -37.8, 145.0), ("Perth", -32.0, 115.9),
    ("Port Moresby", -9.5, 147.2), ("Suva", -18.1, 178.4), ("Sydney", -33.9, 151.2), ("Wellington", -41.3, 174.8),
    // North and Central America.
    ("Albuquerque", 35.1, -106.7), ("Anchorage", 61.2, -149.9), ("Atlanta", 33.7, -84.4), ("Austin", 30.3, -97.7), ("Baltimore", 39.3, -76.6),
    ("Boston", 42.4, -71.1), ("Calgary", 51.0, -114.1), ("Cancun", 21.2, -86.9), ("Charlotte", 35.2, -80.8), ("Chicago", 41.9, -87.6),
    ("Cleveland", 41.5, -81.7), ("Columbus", 40.0, -83.0), ("Dallas", 32.8, -96.8), ("Denver", 39.7, -105.0), ("Detroit", 42.3, -83.0),
    ("Edmonton", 53.5, -113.5), ("El Paso", 31.8, -106.5), ("Guadalajara", 20.7, -103.3), ("Guatemala City", 14.6, -90.5), ("Halifax", 44.6, -63.6),
    ("Havana", 23.1, -82.4), ("Houston", 29.8, -95.4), ("Indianapolis", 39.8, -86.2), ("Jacksonville", 30.3, -81.7), ("Kansas City", 39.1, -94.6),
    ("Kingston", 18.0, -76.8), ("Las Vegas", 36.2, -115.1), ("Los Angeles", 34.1, -118.2), ("Louisville", 38.3, -85.8), ("Managua", 12.1, -86.3),
    ("Memphis", 35.1, -90.0), ("Mexico City", 19.4, -99.1), ("Miami", 25.8, -80.2), ("Milwaukee", 43.0, -87.9), ("Minneapolis", 45.0, -93.3),
    ("Monterrey", 25.7, -100.3), ("Montreal", 45.5, -73.6), ("Nashville", 36.2, -86.8), ("New Orleans", 30.0, -90.1), ("New York", 40.7, -74.0),
    ("Orlando", 28.5, -81.4), ("Ottawa", 45.4, -75.7), ("Panama City", 9.0, -79.5), ("Philadelphia", 40.0, -75.2), ("Phoenix", 33.4, -112.1),
    ("Pittsburgh", 40.4, -80.0), ("Portland", 45.5, -122.7), ("Quebec City", 46.8, -71.2), ("Sacramento", 38.6, -121.5), ("Salt Lake City", 40.8, -111.9),
    ("San Antonio", 29.4, -98.5), ("San Diego", 32.7, -117.2), ("San Francisco", 37.8, -122.4), ("San Jose", 37.3, -121.9), ("San Juan", 18.5, -66.1),
    ("San Salvador", 13.7, -89.2), ("Santo Domingo", 18.5, -69.9), ("Seattle", 47.6, -122.3), ("St. Louis", 38.6, -90.2), ("Tampa", 28.0, -82.5),
    ("Tegucigalpa", 14.1, -87.2), ("Tijuana", 32.5, -117.0), ("Toronto", 43.7, -79.4), ("Tucson", 32.2, -111.0), ("Vancouver", 49.3, -123.1),
    ("Washington", 38.9, -77.0), ("Winnipeg", 49.9, -97.1),
    // South America.
    ("Asuncion", -25.3, -57.6), ("Belo Horizonte", -19.9, -43.9), ("Bogota", 4.7, -74.1), ("Brasilia", -15.8, -47.9), ("Buenos Aires", -34.6, -58.4),
    ("Cali", 3.4, -76.5), ("Caracas", 10.5, -66.9), ("Cordoba", -31.4, -64.2), ("Curitiba", -25.4, -49.3), ("Fortaleza", -3.7, -38.5),
    ("Guayaquil", -2.2, -79.9), ("La Paz", -16.5, -68.1), ("Lima", -12.0, -77.0), ("Manaus", -3.1, -60.0), ("Medellin", 6.2, -75.6),
    ("Montevideo", -34.9, -56.2), ("Porto Alegre", -30.0, -51.2), ("Quito", -0.2, -78.5), ("Recife", -8.1, -34.9), ("Rio de Janeiro", -22.9, -43.2),
    ("Rosario", -32.9, -60.7), ("Salvador", -13.0, -38.5), ("Santiago", -33.4, -70.7), ("Sao Paulo", -23.6, -46.6),
];

/// A place as it is asked about: what to call it, and where it is, to a tenth of a degree.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    pub north: f32,
    pub east: f32,
}

impl Spot {
    /// As it is written down: by its name if that finds it again, and else with where it is.
    pub fn kept(&self) -> String {
        if find(&self.name).as_ref() == Some(self) {
            self.name.clone()
        } else {
            format!("{} ({:.1}, {:.1})", self.name, self.north, self.east)
        }
    }
}
/// Two numbers, north and east, or a town of the list, by its name or how it begins; or "Name (38.7, -9.1)", as one is kept that is not in it.
pub fn find(text: &str) -> Option<Spot> {
    let text = text.trim();
    if let Some((name, at)) = text.strip_suffix(')').and_then(|t| t.rsplit_once('(')) {
        let name = name.trim();
        return find(at).filter(|s| !name.is_empty() && s.name.starts_with(|c: char| c.is_ascii_digit() || c == '-')).map(|s| Spot { name: name.into(), ..s });
    }
    // "52,5 13,4" is written with commas for points where that is the custom.
    let apart: Vec<&str> = text.split([' ', ';']).filter(|s| !s.is_empty()).collect();
    let commas = |s: &str| s.split_once(',').is_some_and(|(a, b)| a.ends_with(|c: char| c.is_ascii_digit()) && b.starts_with(|c: char| c.is_ascii_digit()));
    let german = apart.len() == 2 && apart.iter().all(|s| commas(s));
    let text = &if german { text.replace(',', ".") } else { text.to_owned() };
    let numbers: Vec<&str> = text.split([',', ' ', ';']).filter(|s| !s.is_empty()).collect();
    // And "52,5" may be the first half of that, or two whole numbers: nobody can tell.
    let half = apart.len() == 1 && commas(apart[0]) && !text.contains('.');
    if let ([a, b], false) = (&numbers[..], half) {
        if let (Ok(north), Ok(east)) = (a.parse::<f32>(), b.parse::<f32>()) {
            let tenth = |v: f32| (v * 10.0).round() / 10.0;
            let fits = north.abs() <= 90.0 && east.abs() <= 180.0;
            return fits.then(|| Spot { name: format!("{:.1}, {:.1}", tenth(north), tenth(east)), north: tenth(north), east: tenth(east) });
        }
    }
    let said = plain(text);
    if said.len() < 2 {
        return None;
    }
    let found = TOWNS.iter().find(|t| plain(t.0) == said).or_else(|| TOWNS.iter().filter(|t| plain(t.0).starts_with(&said)).min_by_key(|t| t.0.len()))?;
    Some(Spot { name: found.0.into(), north: found.1, east: found.2 })
}
/// The towns that begin like this, then those with a word that does, the shortest name first. Two numbers are a place too.
pub fn matching(text: &str, most: usize) -> Vec<Spot> {
    if let Some(s) = find(text).filter(|s| s.name.starts_with(|c: char| c.is_ascii_digit() || c == '-')) {
        return vec![s];
    }
    let said = plain(text);
    if said.is_empty() {
        return vec![];
    }
    let rank = |name: &str| {
        let words = || name.split([' ', '-', '.']).any(|w| plain(w).starts_with(&said));
        (plain(name).starts_with(&said)).then_some(0).or_else(|| words().then_some(1))
    };
    let mut all: Vec<_> = TOWNS.iter().filter_map(|t| Some((rank(t.0)?, t.0.len(), t))).collect();
    all.sort_by_key(|a| (a.0, a.1, a.2 .0));
    all.into_iter().take(most).map(|(_, _, t)| Spot { name: t.0.into(), north: t.1, east: t.2 }).collect()
}
/// Without capitals, marks and accents, so that "sao paulo" and "São Paulo" are one.
fn plain(s: &str) -> String {
    s.chars().map(super::find::fold).filter(|c| c.is_alphanumeric()).collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_town_is_found_by_its_name_or_its_beginning() {
        assert_eq!(find("Berlin").map(|s| (s.north, s.east)), Some((52.5, 13.4)));
        assert_eq!(find(" são paulo ").map(|s| s.name), Some("Sao Paulo".into()));
        assert_eq!(find("st louis").map(|s| s.name), Some("St. Louis".into()));
        assert_eq!(find("lisbo").map(|s| s.name), Some("Lisbon".into()));
        for (theirs, ours) in [("Wrocław", "Wroclaw"), ("Gdańsk", "Gdansk"), ("Poznań", "Poznan"), ("Chișinău", "Chisinau"), ("Zürich", "Zurich")] {
            assert_eq!(find(theirs).map(|s| s.name).as_deref(), Some(ours));
        }
        assert_eq!(find("x"), None);
        assert_eq!(find("Nowhereville"), None);
    }
    #[test]
    fn two_numbers_are_a_place_too_and_only_to_a_tenth() {
        let s = find("38.7223, -9.1393").unwrap();
        assert_eq!((s.north, s.east, s.name.as_str()), (38.7, -9.1, "38.7, -9.1"));
        assert_eq!(find("-33.87 151.21").map(|s| (s.north, s.east)), Some((-33.9, 151.2)));
        assert_eq!(find("95, 10"), None);
        // One that was looked up is found again by where it is, and one of the list by its name.
        let far = Spot { name: "Springfield, Illinois".into(), north: 39.8, east: -89.6 };
        assert_eq!((far.kept().as_str(), find(&far.kept())), ("Springfield, Illinois (39.8, -89.6)", Some(far.clone())));
        assert_eq!(find("Berlin").unwrap().kept(), "Berlin");
        assert_eq!(Spot { name: "Berlin".into(), ..far }.kept(), "Berlin (39.8, -89.6)", "another one of that name");
        for odd in ["(1, 2)", "x (", "x ()", "x (Berlin)", "x (95, 1)", ")", "()"] {
            assert_eq!(find(odd), None, "{odd}");
        }
        assert_eq!(find("10, 190"), None);
        // With commas for points, and the first half of that.
        assert_eq!(find("52,5 13,4").map(|s| (s.north, s.east)), Some((52.5, 13.4)));
        assert_eq!(find("52,5"), None);
        assert_eq!(find("52, 13").map(|s| (s.north, s.east)), Some((52.0, 13.0)));
    }
    #[test]
    fn what_is_offered_begins_like_what_is_typed() {
        let names = |s: &str| matching(s, 3).into_iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names("cebu"), ["Cebu"]);
        assert_eq!(names("york"), ["York", "New York"].iter().filter(|n| TOWNS.iter().any(|t| t.0 == **n)).map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(names("38.7 -9.1"), ["38.7, -9.1"]);
        assert!(names("").is_empty() && names("zzz").is_empty() && matching("s", 6).len() == 6);
    }
    #[test]
    fn every_town_is_on_the_globe_and_there_once() {
        let mut names: Vec<String> = TOWNS.iter().map(|t| plain(t.0)).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n);
        assert!(TOWNS.iter().all(|t| t.1.abs() <= 90.0 && t.2.abs() <= 180.0 && (t.1 * 10.0).fract().abs() < 0.001));
    }
}
