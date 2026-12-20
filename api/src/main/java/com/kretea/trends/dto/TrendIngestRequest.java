package com.kretea.trends.dto;

import jakarta.validation.constraints.NotBlank;
import jakarta.validation.constraints.Pattern;
import jakarta.validation.constraints.Size;
import lombok.Data;

import java.util.ArrayList;
import java.util.List;

@Data
public class TrendIngestRequest {

    private static final String HTTP_URL = "(?i)^https?://\\S+$";
    // #rgb, #rgba, #rrggbb or #rrggbbaa
    private static final String HEX_COLOR = "^#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$";

    @NotBlank
    @Size(max = 1000)
    @Pattern(regexp = HTTP_URL, message = "must be an http(s) URL")
    private String sourceUrl;

    @NotBlank
    @Size(max = 1000)
    @Pattern(regexp = HTTP_URL, message = "must be an http(s) URL")
    private String imageUrl;

    @Size(max = 500)
    private String title;

    @Size(max = 20)
    private List<@NotBlank @Size(max = 255) String> styleTags;

    @Size(max = 20)
    private List<@NotBlank @Pattern(regexp = HEX_COLOR, message = "must be a hex color like #1a2b3c") String> primaryColors;

    public List<String> getStyleTags() {
        return styleTags == null ? new ArrayList<>() : styleTags;
    }

    public List<String> getPrimaryColors() {
        return primaryColors == null ? new ArrayList<>() : primaryColors;
    }
}
