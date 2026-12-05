<script setup lang="ts">
import { computed } from 'vue'

/** The validation messages of one field. */
const props = withDefaults(defineProps<{ messages?: string | string[] | null }>(), { messages: null })

const list = computed(() => (props.messages === null || props.messages === undefined || props.messages === '' ? [] : Array.isArray(props.messages) ? props.messages : [props.messages]))
</script>

<template>
    <ul v-if="list.length" data-noerd-field-error class="text-sm text-red-600 space-y-1">
        <li v-for="(message, index) in list" :key="index">{{ message }}</li>
    </ul>
</template>
