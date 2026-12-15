use rusqlite::{Connection, Row, Transaction, params};

use flower_domain::{
    AppResult,
    domain::{Attribution, ContentStatus},
    flower::{BloomPeriod, Flower, FlowerImage},
};

pub(super) fn migrate(transaction: &Transaction<'_>) -> AppResult<()> {
    let legacy: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('flowers') WHERE name = 'record')",
        [],
        |row| row.get(0),
    )?;
    if legacy {
        transaction.execute_batch("ALTER TABLE flowers RENAME TO legacy_flowers;")?;
    }
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS flowers (
            id TEXT PRIMARY KEY NOT NULL,
            common_name TEXT NOT NULL,
            scientific_name TEXT NOT NULL,
            bloom_start_month INTEGER NOT NULL CHECK (bloom_start_month BETWEEN 1 AND 12),
            bloom_end_month INTEGER NOT NULL CHECK (bloom_end_month BETWEEN 1 AND 12),
            description TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('Demo', 'Available', 'Unavailable', 'Stale')),
            source_name TEXT,
            source_url TEXT,
            source_license TEXT,
            source_verified INTEGER NOT NULL CHECK (source_verified IN (0, 1))
        );
        CREATE TABLE IF NOT EXISTS flower_regions (
            flower_id TEXT NOT NULL REFERENCES flowers(id) ON DELETE CASCADE,
            position INTEGER NOT NULL CHECK (position >= 0),
            region TEXT NOT NULL,
            PRIMARY KEY (flower_id, position)
        );
        CREATE INDEX IF NOT EXISTS flower_regions_by_name ON flower_regions(region, flower_id);
        CREATE TABLE IF NOT EXISTS flower_images (
            flower_id TEXT PRIMARY KEY NOT NULL REFERENCES flowers(id) ON DELETE CASCADE,
            asset_id TEXT NOT NULL,
            relative_path TEXT NOT NULL,
            source_name TEXT,
            source_url TEXT,
            source_license TEXT,
            source_verified INTEGER NOT NULL CHECK (source_verified IN (0, 1)),
            commercial_use_allowed INTEGER CHECK (commercial_use_allowed IN (0, 1))
        );",
    )?;
    if legacy {
        let mut query = transaction.prepare("SELECT id, record FROM legacy_flowers ORDER BY id")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let json: String = row.get(1)?;
            let flower: Flower = serde_json::from_str(&json)
                .map_err(|error| format!("failed to migrate flower {id}: {error}"))?;
            if flower.id != id {
                return Err(format!("flower ID mismatch in legacy row {id}").into());
            }
            write(transaction, &flower)
                .map_err(|error| format!("failed to migrate flower {id}: {error}"))?;
        }
        drop(rows);
        drop(query);
        transaction.execute_batch("DROP TABLE legacy_flowers;")?;
    }
    Ok(())
}

pub(super) fn seed_if_missing(transaction: &Transaction<'_>, flower: &Flower) -> AppResult<()> {
    let present: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM flowers WHERE id = ?1)",
        [&flower.id],
        |row| row.get(0),
    )?;
    if !present {
        write(transaction, flower)?;
    }
    Ok(())
}

pub(super) fn write(transaction: &Transaction<'_>, flower: &Flower) -> AppResult<()> {
    flower.validate()?;
    let status = match flower.status {
        ContentStatus::Demo => "Demo",
        ContentStatus::Available => "Available",
        ContentStatus::Unavailable => "Unavailable",
        ContentStatus::Stale => "Stale",
    };
    transaction.execute(
        "INSERT INTO flowers (id, common_name, scientific_name, bloom_start_month, bloom_end_month,
            description, status, source_name, source_url, source_license, source_verified)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET common_name=excluded.common_name,
            scientific_name=excluded.scientific_name, bloom_start_month=excluded.bloom_start_month,
            bloom_end_month=excluded.bloom_end_month, description=excluded.description,
            status=excluded.status, source_name=excluded.source_name, source_url=excluded.source_url,
            source_license=excluded.source_license, source_verified=excluded.source_verified",
        params![
            flower.id, flower.common_name, flower.scientific_name,
            flower.bloom_period.start_month, flower.bloom_period.end_month,
            flower.description, status, flower.source.source_name, flower.source.source_url,
            flower.source.license, flower.source.verified,
        ],
    )?;
    transaction.execute(
        "DELETE FROM flower_regions WHERE flower_id = ?1",
        [&flower.id],
    )?;
    let mut insert_region = transaction
        .prepare("INSERT INTO flower_regions (flower_id, position, region) VALUES (?1, ?2, ?3)")?;
    for (position, region) in flower.distribution.iter().enumerate() {
        insert_region.execute(params![flower.id, position as i64, region])?;
    }
    if let Some(image) = &flower.image {
        transaction.execute(
            "INSERT INTO flower_images (flower_id, asset_id, relative_path, source_name, source_url,
                source_license, source_verified, commercial_use_allowed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(flower_id) DO UPDATE SET asset_id=excluded.asset_id,
                relative_path=excluded.relative_path, source_name=excluded.source_name,
                source_url=excluded.source_url, source_license=excluded.source_license,
                source_verified=excluded.source_verified, commercial_use_allowed=excluded.commercial_use_allowed",
            params![
                flower.id, image.asset_id, image.relative_path, image.attribution.source_name,
                image.attribution.source_url, image.attribution.license, image.attribution.verified,
                image.commercial_use_allowed,
            ],
        )?;
    } else {
        transaction.execute(
            "DELETE FROM flower_images WHERE flower_id = ?1",
            [&flower.id],
        )?;
    }
    Ok(())
}

pub(super) fn read(connection: &Connection, id: Option<&str>) -> AppResult<Vec<Flower>> {
    let mut query = connection.prepare(
        "SELECT f.id, f.common_name, f.scientific_name, f.bloom_start_month, f.bloom_end_month,
                f.description, f.status, f.source_name, f.source_url, f.source_license,
                f.source_verified, i.asset_id, i.relative_path, i.source_name, i.source_url,
                i.source_license, i.source_verified, i.commercial_use_allowed, r.region
         FROM flowers f
         LEFT JOIN flower_images i ON i.flower_id = f.id
         LEFT JOIN flower_regions r ON r.flower_id = f.id
         WHERE ?1 IS NULL OR f.id = ?1
         ORDER BY f.id, r.position",
    )?;
    let mut rows = query.query([id])?;
    let mut flowers: Vec<Flower> = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        if flowers.last().is_none_or(|flower| flower.id != id) {
            flowers.push(read_flower(row, id)?);
        }
        if let Some(region) = row.get::<_, Option<String>>(18)? {
            flowers.last_mut().unwrap().distribution.push(region);
        }
    }
    Ok(flowers)
}

fn read_flower(row: &Row<'_>, id: String) -> AppResult<Flower> {
    let status = match row.get_ref(6)?.as_str()? {
        "Demo" => ContentStatus::Demo,
        "Available" => ContentStatus::Available,
        "Unavailable" => ContentStatus::Unavailable,
        "Stale" => ContentStatus::Stale,
        other => return Err(format!("invalid flower status: {other}").into()),
    };
    let image = if let Some(asset_id) = row.get(11)? {
        Some(FlowerImage {
            asset_id,
            relative_path: row.get(12)?,
            attribution: read_attribution(row, 13)?,
            commercial_use_allowed: row.get(17)?,
        })
    } else {
        None
    };
    Ok(Flower {
        id,
        common_name: row.get(1)?,
        scientific_name: row.get(2)?,
        bloom_period: BloomPeriod {
            start_month: row.get(3)?,
            end_month: row.get(4)?,
        },
        description: row.get(5)?,
        status,
        source: read_attribution(row, 7)?,
        distribution: Vec::new(),
        image,
    })
}

fn read_attribution(row: &Row<'_>, first: usize) -> rusqlite::Result<Attribution> {
    Ok(Attribution {
        source_name: row.get(first)?,
        source_url: row.get(first + 1)?,
        license: row.get(first + 2)?,
        verified: row.get(first + 3)?,
    })
}
