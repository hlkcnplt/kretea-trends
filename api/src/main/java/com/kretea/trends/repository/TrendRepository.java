package com.kretea.trends.repository;

import com.kretea.trends.model.Trend;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.Pageable;
import org.springframework.data.jpa.repository.JpaRepository;
import org.springframework.data.jpa.repository.Query;
import org.springframework.data.repository.query.Param;
import org.springframework.stereotype.Repository;

import java.util.UUID;

@Repository
public interface TrendRepository extends JpaRepository<Trend, UUID> {

    boolean existsBySourceUrl(String sourceUrl);

    /**
     * Case-insensitive partial match on style tags. {@code pattern} must be a
     * lower-cased LIKE pattern (see {@link #searchByTag}) with wildcards escaped by '!'.
     * EXISTS avoids duplicate rows (and wrong counts) when several tags match.
     */
    @Query("""
            select t from Trend t
            where exists (
                select 1 from Trend x join x.styleTags s
                where x = t and lower(s) like :pattern escape '!')
            """)
    Page<Trend> findByStyleTagLike(@Param("pattern") String pattern, Pageable pageable);

    default Page<Trend> searchByTag(String tag, Pageable pageable) {
        String escaped = tag.trim().toLowerCase(java.util.Locale.ROOT)
                .replace("!", "!!").replace("%", "!%").replace("_", "!_");
        return findByStyleTagLike("%" + escaped + "%", pageable);
    }
}
