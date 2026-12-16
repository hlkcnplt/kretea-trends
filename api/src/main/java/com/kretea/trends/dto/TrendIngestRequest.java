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
    private List<@NotBlank @Size(max = 255) String> primaryColors;

    public List<String> getStyleTags() {
        return styleTags == null ? new ArrayList<>() : styleTags;
    }

    public List<String> getPrimaryColors() {
        return primaryColors == null ? new ArrayList<>() : primaryColors;
    }
}
