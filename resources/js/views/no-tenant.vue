<script setup lang="ts">
import { __ } from '../runtime/i18n'
</script>

<template>
    <div class="flex flex-col gap-6">
        <div class="p-4">
            {{ __('You are currently not assigned to any tenant. Please contact your administrator to get access to the application.') }}
        </div>
    </div>
</template>
